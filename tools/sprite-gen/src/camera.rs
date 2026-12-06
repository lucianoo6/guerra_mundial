//! Câmera ortográfica e tabela das 8 direções reais.

use crate::vec3::Vec3;

pub const DIRS: [(&str, f32); 8] = [
    ("norte", 0.0),
    ("nordeste", 45.0),
    ("leste", 90.0),
    ("sudeste", 135.0),
    ("sul", 180.0),
    ("sudoeste", 225.0),
    ("oeste", 270.0),
    ("noroeste", 315.0),
];

pub const DEFAULT_ELEV_DEG: f32 = 38.0;
pub const PROP_ELEV_DEG: f32 = 90.0;
pub const PROP_YAW_DEG: f32 = 0.0;
pub const PROP_SPAN: f32 = 7.8;

#[derive(Clone, Copy, Debug)]
pub struct OrthoCamera {
    pub fwd: Vec3,
    pub up: Vec3,
    pub span: f32,
    pub cos_yaw: f32,
    pub sin_yaw: f32,
}

impl OrthoCamera {
    pub fn new(yaw_deg: f32, span: f32, elev_deg: f32) -> Self {
        let e = elev_deg.to_radians();
        let (se, ce) = e.sin_cos();
        let fwd = Vec3::new(0.0, ce, -se);
        let up = Vec3::new(0.0, se, ce);
        let th = yaw_deg.to_radians();
        let (st, ct) = th.sin_cos();
        Self {
            fwd,
            up,
            span,
            cos_yaw: ct,
            sin_yaw: st,
        }
    }

    /// Origem do raio ortográfico para o pixel `(px, py)` em grade `n × n`.
    #[inline]
    pub fn ray_origin(&self, px: u32, py: u32, n: u32) -> Vec3 {
        let nf = n as f32;
        let sx = ((px as f32 + 0.5) / nf * 2.0 - 1.0) * self.span;
        let sy = -((py as f32 + 0.5) / nf * 2.0 - 1.0) * self.span;
        Vec3::new(sx, 0.0, 0.0) + self.up * sy - self.fwd * 30.0
    }

    /// Transforma ponto ou vetor do espaço do mundo para o espaço do modelo (rotação inversa em Z).
    #[inline]
    pub fn to_model(&self, p: Vec3) -> Vec3 {
        Vec3::new(
            p.x * self.cos_yaw - p.y * self.sin_yaw,
            p.x * self.sin_yaw + p.y * self.cos_yaw,
            p.z,
        )
    }
}
