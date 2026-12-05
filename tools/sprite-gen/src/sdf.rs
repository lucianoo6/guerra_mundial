//! Primitivas SDF, acumulador `Scene` e utilitários determinísticos de hash.

use crate::vec3::Vec3;

#[derive(Clone, Copy, Debug)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// Acumula `(distância, material)` com `min` exato.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub d: f32,
    pub mat: u8,
}

impl Scene {
    #[inline]
    pub const fn new() -> Self {
        Self { d: 1e9, mat: 0 }
    }

    #[inline]
    pub fn add(&mut self, dist: f32, mat: u8) {
        if dist < self.d {
            self.d = dist;
            self.mat = mat;
        }
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
pub fn box_sdf(p: Vec3, c: Vec3, h: Vec3, r: f32) -> f32 {
    let qx = (p.x - c.x).abs() - h.x + r;
    let qy = (p.y - c.y).abs() - h.y + r;
    let qz = (p.z - c.z).abs() - h.z + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    let oz = qz.max(0.0);
    let out = (ox * ox + oy * oy + oz * oz).sqrt();
    let inn = qx.max(qy).max(qz).min(0.0);
    out + inn - r
}

#[inline]
pub fn cyl_sdf(p: Vec3, c: Vec3, r: f32, hl: f32, axis: Axis, rr: f32) -> f32 {
    let (da, db, dax) = match axis {
        Axis::X => (p.y - c.y, p.z - c.z, p.x - c.x),
        Axis::Y => (p.x - c.x, p.z - c.z, p.y - c.y),
        Axis::Z => (p.x - c.x, p.y - c.y, p.z - c.z),
    };
    let d1 = (da * da + db * db).sqrt() - r + rr;
    let d2 = dax.abs() - hl + rr;
    let ox = d1.max(0.0);
    let oy = d2.max(0.0);
    (ox * ox + oy * oy).sqrt() + d1.max(d2).min(0.0) - rr
}

#[inline]
pub fn sphere_sdf(p: Vec3, c: Vec3, r: f32) -> f32 {
    (p - c).len() - r
}

#[inline]
pub fn rot_x(p: Vec3, c: Vec3, ang: f32) -> Vec3 {
    let (sa, ca) = ang.sin_cos();
    let y = p.y - c.y;
    let z = p.z - c.z;
    Vec3::new(p.x, c.y + y * ca - z * sa, c.z + y * sa + z * ca)
}

/// Hash determinístico inteiro (SplitMix32) para parametrização procedural sem RNG global.
#[inline]
pub fn hash_u32(mut x: u32) -> u32 {
    x = x.wrapping_add(0x9E37_79B9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    x ^ (x >> 16)
}

/// Converte uma semente + índice em `[0.0, 1.0]` determinístico.
#[inline]
pub fn hash_f32(seed: u32, salt: u32) -> f32 {
    let h = hash_u32(seed ^ hash_u32(salt));
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

/// Interpola determinísticamente no intervalo `[min, max]`.
#[inline]
pub fn hash_range(seed: u32, salt: u32, min: f32, max: f32) -> f32 {
    min + hash_f32(seed, salt) * (max - min)
}

/// União suave polinomial (raio de concordância `k`).
#[inline]
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// Interseção suave (chanfro arredondado de raio `k`).
#[inline]
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// Cápsula entre os pontos `a` e `b` com raio `r`.
#[inline]
pub fn capsule_sdf(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = (pa.dot(ba) / ba.dot(ba).max(1e-9)).clamp(0.0, 1.0);
    (pa - ba * h).len() - r
}

/// Toro com eixo de revolução `axis`, raio maior `big` e raio do tubo `small`.
#[inline]
pub fn torus_sdf(p: Vec3, c: Vec3, big: f32, small: f32, axis: Axis) -> f32 {
    let (da, db, dax) = match axis {
        Axis::X => (p.y - c.y, p.z - c.z, p.x - c.x),
        Axis::Y => (p.x - c.x, p.z - c.z, p.y - c.y),
        Axis::Z => (p.x - c.x, p.y - c.y, p.z - c.z),
    };
    let q = (da * da + db * db).sqrt() - big;
    (q * q + dax * dax).sqrt() - small
}

/// Distância com sinal a um semiespaço: plano pelo ponto `(y0, z0)` com normal `(ny, nz)` no perfil Y-Z.
#[inline]
pub fn plane_yz(p: Vec3, y0: f32, z0: f32, ny: f32, nz: f32) -> f32 {
    let l = (ny * ny + nz * nz).sqrt().max(1e-9);
    ((p.y - y0) * ny + (p.z - z0) * nz) / l
}

/// Rotação em torno do eixo Z passando por `c`.
#[inline]
pub fn rot_z(p: Vec3, c: Vec3, ang: f32) -> Vec3 {
    let (sa, ca) = ang.sin_cos();
    let x = p.x - c.x;
    let y = p.y - c.y;
    Vec3::new(c.x + x * ca - y * sa, c.y + x * sa + y * ca, p.z)
}

/// Repetição periódica centrada: devolve a coordenada local em `[-period/2, period/2]`.
#[inline]
pub fn rep(v: f32, period: f32) -> f32 {
    v - period * (v / period).round()
}

/// Repetição limitada a `count` instâncias centradas em zero.
#[inline]
pub fn rep_lim(v: f32, period: f32, count: usize) -> f32 {
    let half = (count.max(1) - 1) as f32 * 0.5;
    v - period * (v / period).round().clamp(-half, half)
}
