//! Kit de peças compartilhado por todos os veículos ("modelo dos tanques").
//!
//! Convenção: x = direita, y = frente, z = cima, solo em z = 0. Peças laterais recebem o
//! ponto espelhado `q = (|x|, y, z)` e são modeladas no lado +x (lado externo = +x).

use crate::materials::{
    MAT_GRILLE, MAT_HULL, MAT_LAMP, MAT_LAMP_RED, MAT_METAL, MAT_OPTICS, MAT_RUBBER, MAT_STEEL,
    MAT_TEAM, MAT_TRACK,
};
use crate::sdf::{box_sdf, capsule_sdf, cyl_sdf, rep, rep_lim, smax, smin, torus_sdf, Axis, Scene};
use crate::vec3::Vec3;

const TAU: f32 = std::f32::consts::TAU;

/// Ponto espelhado no plano x = 0 (peças simétricas esquerda/direita).
#[inline]
pub fn mirror_x(p: Vec3) -> Vec3 {
    Vec3::new(p.x.abs(), p.y, p.z)
}

/// `true` quando a caixa envolvente do grupo está mais longe que a melhor distância atual.
#[inline]
pub fn culled(p: Vec3, sc: &Scene, c: Vec3, h: Vec3) -> bool {
    box_sdf(p, c, h, 0.0) > sc.d
}

/// Poliedro convexo por interseção suave de semiespaços `(normal, ponto)`; `k` = chanfro.
pub fn polytope(p: Vec3, planes: &[(Vec3, Vec3)], k: f32) -> f32 {
    let mut iter = planes.iter().map(|&(n, o)| (p - o).dot(n.normalize()));
    let first = iter.next().unwrap_or(1e9);
    iter.fold(first, |d, v| smax(d, v, k))
}

/// Junta de painel (sulco fino) no plano y = const, só perto da superfície `d`.
pub fn seam_y(p: Vec3, d: f32, y: f32) -> f32 {
    let g = ((p.y - y).abs() - 0.012).max(-d - 0.018);
    d.max(-g)
}

/// Junta de painel (sulco fino) no plano x = const, só perto da superfície `d`.
pub fn seam_x(p: Vec3, d: f32, x: f32) -> f32 {
    let g = ((p.x - x).abs() - 0.012).max(-d - 0.018);
    d.max(-g)
}

// ---------------------------------------------------------------------------------------
// Esteira, rodas de apoio, roda motriz e roda tensora
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct TrackSpec {
    /// Centro da esteira em x (lado +x).
    pub x: f32,
    pub half_w: f32,
    /// Roda tensora (frente).
    pub idler_y: f32,
    pub idler_z: f32,
    pub idler_r: f32,
    /// Roda motriz (traseira).
    pub sprocket_y: f32,
    pub sprocket_z: f32,
    pub sprocket_r: f32,
    pub wheel_r: f32,
    pub wheels: usize,
    pub wheel_y0: f32,
    pub wheel_y1: f32,
    pub return_rollers: usize,
    /// Espessura da banda de elos.
    pub thick: f32,
    /// Passo dos elos.
    pub pitch: f32,
}

impl TrackSpec {
    fn wheel_z(&self) -> f32 {
        self.wheel_r + self.thick
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        let top = (self.idler_z + self.idler_r).max(self.sprocket_z + self.sprocket_r) + self.thick;
        let y0 = self.sprocket_y - self.sprocket_r - self.thick;
        let y1 = self.idler_y + self.idler_r + self.thick;
        (
            Vec3::new(self.x, (y0 + y1) * 0.5, top * 0.5),
            Vec3::new(self.half_w + 0.14, (y1 - y0) * 0.5 + 0.08, top * 0.5 + 0.08),
        )
    }
}

#[inline]
fn capsule2(y: f32, z: f32, a: (f32, f32), b: (f32, f32), r: f32) -> f32 {
    let (pay, paz) = (y - a.0, z - a.1);
    let (bay, bz) = (b.0 - a.0, b.1 - a.1);
    let h = ((pay * bay + paz * bz) / (bay * bay + bz * bz).max(1e-9)).clamp(0.0, 1.0);
    let (dy, dz) = (pay - bay * h, paz - bz * h);
    (dy * dy + dz * dz).sqrt() - r
}

/// Perfil externo do laço da esteira no plano Y-Z (negativo dentro).
fn track_outline(t: &TrackSpec, y: f32, z: f32) -> f32 {
    let upper = capsule2(
        y,
        z,
        (t.sprocket_y, t.sprocket_z),
        (t.idler_y, t.idler_z),
        (t.idler_r + t.sprocket_r) * 0.5 + t.thick,
    );
    let wz = t.wheel_z();
    let lower = capsule2(
        y,
        z,
        (t.wheel_y0, wz),
        (t.wheel_y1, wz),
        t.wheel_r + t.thick,
    );
    smin(upper, lower, 0.35)
}

/// Coordenada aproximada ao longo do laço, usada para espaçar elos e garras.
fn track_arc(t: &TrackSpec, y: f32, z: f32) -> f32 {
    let zc = (t.idler_z + t.wheel_z()) * 0.5;
    if y > t.idler_y {
        t.idler_y + t.idler_r * (y - t.idler_y).atan2((z - zc).abs())
    } else if y < t.sprocket_y {
        t.sprocket_y - t.sprocket_r * (t.sprocket_y - y).atan2((z - zc).abs())
    } else {
        y
    }
}

/// Esteira completa: banda de elos com garras e sulco-guia, rodas de apoio, roletes,
/// roda tensora e roda motriz dentada. Recebe o ponto espelhado `q`.
pub fn track_assembly(q: Vec3, sc: &mut Scene, t: &TrackSpec) {
    let (bc, bh) = t.bounds();
    if culled(q, sc, bc, bh) {
        return;
    }

    let u = track_arc(t, q.y, q.z);
    let link = 0.5 + 0.5 * (TAU * u / t.pitch).cos();
    let outline = track_outline(t, q.y, q.z) - 0.022 * link * link * link;
    let band2 = (outline + t.thick).abs() - t.thick;
    let mut band = smax(band2, (q.x - t.x).abs() - t.half_w, 0.03);
    let groove = ((q.x - t.x).abs() - 0.03).max(outline + 0.025);
    band = band.max(-groove);
    sc.add(band, MAT_TRACK);

    // Rodas de apoio
    let wz = t.wheel_z();
    let n = t.wheels.max(2);
    let step = (t.wheel_y1 - t.wheel_y0) / (n - 1) as f32;
    let mid = (t.wheel_y0 + t.wheel_y1) * 0.5;
    let wy = q.y - rep_lim(q.y - mid, step, n);
    road_wheel(q, sc, Vec3::new(t.x, wy, wz), t.wheel_r, t.half_w * 0.88);

    // Roletes de retorno
    if t.return_rollers > 0 {
        let rz = t.idler_z + t.idler_r - 0.10;
        let rmid = (t.idler_y + t.sprocket_y) * 0.5;
        let rstep = if t.return_rollers > 1 {
            (t.idler_y - t.sprocket_y) * 0.62 / (t.return_rollers - 1) as f32
        } else {
            1.0
        };
        let ry = q.y - rep_lim(q.y - rmid, rstep, t.return_rollers);
        sc.add(
            cyl_sdf(
                q,
                Vec3::new(t.x - 0.04, ry, rz),
                0.10,
                t.half_w * 0.55,
                Axis::X,
                0.02,
            ),
            MAT_METAL,
        );
    }

    // Roda tensora
    road_wheel(
        q,
        sc,
        Vec3::new(t.x, t.idler_y, t.idler_z),
        t.idler_r - 0.03,
        t.half_w * 0.80,
    );

    // Roda motriz dentada
    let c = Vec3::new(t.x, t.sprocket_y, t.sprocket_z);
    let (dy, dz) = (q.y - c.y, q.z - c.z);
    let ang = dz.atan2(dy);
    let r_eff = t.sprocket_r - 0.05 + 0.04 * (1.4 * (11.0 * ang).cos()).clamp(-1.0, 1.0);
    let d2 = ((dy * dy + dz * dz).sqrt() - r_eff) * 0.5;
    sc.add(
        smax(d2, (q.x - c.x).abs() - t.half_w * 0.85, 0.02),
        MAT_METAL,
    );
    hub(q, sc, c, t.sprocket_r * 0.42, t.half_w * 0.85);
}

/// Cubo central com tampa de aço saliente na face externa.
fn hub(q: Vec3, sc: &mut Scene, c: Vec3, r: f32, face_hl: f32) {
    sc.add(
        cyl_sdf(
            q,
            Vec3::new(c.x + face_hl, c.y, c.z),
            r,
            0.035,
            Axis::X,
            0.015,
        ),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(
            q,
            Vec3::new(c.x + face_hl + 0.04, c.y, c.z),
            r * 0.45,
            0.03,
            Axis::X,
            0.01,
        ),
        MAT_STEEL,
    );
}

/// Roda de apoio dupla: banda de borracha, disco pintado rebaixado e cubo.
pub fn road_wheel(q: Vec3, sc: &mut Scene, c: Vec3, r: f32, hl: f32) {
    if culled(q, sc, c, Vec3::new(hl + 0.1, r + 0.02, r + 0.02)) {
        return;
    }
    let gap = cyl_sdf(q, c, r + 0.05, 0.035, Axis::X, 0.0);
    sc.add(cyl_sdf(q, c, r, hl, Axis::X, 0.03).max(-gap), MAT_RUBBER);
    let face = c.x + hl;
    let dish = cyl_sdf(
        q,
        Vec3::new(face + 0.02, c.y, c.z),
        r * 0.62,
        0.03,
        Axis::X,
        0.015,
    );
    let disc = cyl_sdf(q, c, r - 0.06, hl + 0.012, Axis::X, 0.02)
        .max(-dish)
        .max(-gap);
    sc.add(disc, MAT_METAL);
    hub(q, sc, c, r * 0.30, hl - 0.03);
}

// ---------------------------------------------------------------------------------------
// Rodas para veículos sobre rodas
// ---------------------------------------------------------------------------------------

/// Pneu com banda de rodagem, aro rebaixado, cubo e porcas (lado externo = +x).
pub fn tire_wheel(q: Vec3, sc: &mut Scene, c: Vec3, r: f32, hl: f32) {
    if culled(q, sc, c, Vec3::new(hl + 0.08, r + 0.05, r + 0.05)) {
        return;
    }
    let (dy, dz) = (q.y - c.y, q.z - c.z);
    let ang = dz.atan2(dy);
    let tread = 0.011 * (1.4 * (30.0 * ang).cos()).clamp(-1.0, 1.0);
    let face = c.x + hl;
    let recess = cyl_sdf(q, Vec3::new(face, c.y, c.z), r * 0.60, 0.06, Axis::X, 0.02);
    let tire = ((cyl_sdf(q, c, r, hl, Axis::X, 0.11) - tread) * 0.7).max(-recess);
    sc.add(tire, MAT_RUBBER);
    sc.add(
        cyl_sdf(
            q,
            Vec3::new(face - 0.06, c.y, c.z),
            r * 0.60,
            0.03,
            Axis::X,
            0.015,
        ),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(
            q,
            Vec3::new(face - 0.02, c.y, c.z),
            r * 0.22,
            0.04,
            Axis::X,
            0.015,
        ),
        MAT_STEEL,
    );
    let rho = (dy * dy + dz * dz).sqrt();
    let a = rep(ang, TAU / 8.0);
    let rb = r * 0.38;
    let bolt =
        ((rho * a.cos() - rb).powi(2) + (rho * a.sin()).powi(2) + (q.x - (face - 0.03)).powi(2))
            .sqrt()
            - 0.028;
    sc.add(bolt, MAT_STEEL);
}

// ---------------------------------------------------------------------------------------
// Saia lateral, grades, escotilhas, faróis, lançadores de fumaça
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct SkirtSpec {
    /// Face interna da saia (x).
    pub x: f32,
    pub y0: f32,
    pub y1: f32,
    pub z_bot: f32,
    pub z_top: f32,
    pub thick: f32,
    pub seg_len: f32,
}

/// Saia blindada segmentada com fileira de parafusos e chanfro dianteiro (ponto espelhado).
pub fn side_skirt(q: Vec3, sc: &mut Scene, s: &SkirtSpec) {
    let c = Vec3::new(
        s.x + s.thick * 0.5,
        (s.y0 + s.y1) * 0.5,
        (s.z_bot + s.z_top) * 0.5,
    );
    let h = Vec3::new(
        s.thick * 0.5,
        (s.y1 - s.y0) * 0.5,
        (s.z_top - s.z_bot) * 0.5,
    );
    if culled(q, sc, c, h + Vec3::new(0.05, 0.05, 0.05)) {
        return;
    }
    let mut d = box_sdf(q, c, h, 0.015);
    let chamfer = (q.y - (s.y1 - 0.45)) * 0.6 - (q.z - s.z_bot) * 0.8 - 0.12;
    d = smax(d, chamfer, 0.04);
    let outer = s.x + s.thick;
    let local = rep(q.y - s.y0, s.seg_len);
    let joint = (local.abs() - 0.012).max(-(q.x - (outer - 0.018)));
    sc.add(d.max(-joint), MAT_HULL);
    if q.y > s.y0 + 0.05 && q.y < s.y1 - 0.5 {
        let by = q.y - rep(q.y - s.y0 - 0.12, 0.26);
        sc.add(
            (q - Vec3::new(outer, by, s.z_top - 0.06)).len() - 0.022,
            MAT_HULL,
        );
    }
}

/// Grade de motor elevada: moldura, aletas e fundo escuro. `c` = centro da base (topo do deck).
pub fn engine_grille(p: Vec3, sc: &mut Scene, c: Vec3, hx: f32, hy: f32, pitch: f32) {
    let raise = 0.05;
    let bc = Vec3::new(c.x, c.y, c.z + raise * 0.5);
    let bh = Vec3::new(hx, hy, raise * 0.5);
    if culled(p, sc, bc, bh + Vec3::new(0.03, 0.03, 0.03)) {
        return;
    }
    let outer = box_sdf(p, bc, bh, 0.012);
    let inner = box_sdf(p, bc, Vec3::new(hx - 0.06, hy - 0.06, raise), 0.0);
    sc.add(outer.max(-inner), MAT_HULL);
    sc.add(
        box_sdf(
            p,
            Vec3::new(c.x, c.y, c.z - 0.005),
            Vec3::new(hx - 0.05, hy - 0.05, 0.02),
            0.0,
        ),
        MAT_GRILLE,
    );
    let count = ((2.0 * (hy - 0.08)) / pitch).floor().max(1.0) as usize;
    let ly = rep_lim(p.y - c.y, pitch, count);
    sc.add(
        box_sdf(
            Vec3::new(p.x, ly, p.z),
            Vec3::new(c.x, 0.0, c.z + raise * 0.35),
            Vec3::new(hx - 0.07, pitch * 0.22, raise * 0.35),
            0.006,
        ),
        MAT_METAL,
    );
}

/// Escotilha redonda: anel, tampa, dobradiça e alça. `c` = centro sobre a superfície.
pub fn hatch(p: Vec3, sc: &mut Scene, c: Vec3, r: f32) {
    if culled(p, sc, c, Vec3::new(r + 0.08, r + 0.08, 0.16)) {
        return;
    }
    sc.add(
        cyl_sdf(p, Vec3::new(c.x, c.y, c.z + 0.035), r, 0.035, Axis::Z, 0.02),
        MAT_HULL,
    );
    sc.add(
        cyl_sdf(
            p,
            Vec3::new(c.x, c.y, c.z + 0.085),
            r - 0.05,
            0.022,
            Axis::Z,
            0.015,
        ),
        MAT_HULL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(c.x, c.y - r + 0.02, c.z + 0.07),
            Vec3::new(r * 0.45, 0.04, 0.03),
            0.012,
        ),
        MAT_METAL,
    );
    sc.add(
        capsule_sdf(
            p,
            Vec3::new(c.x - r * 0.3, c.y + r * 0.35, c.z + 0.13),
            Vec3::new(c.x + r * 0.3, c.y + r * 0.35, c.z + 0.13),
            0.016,
        ),
        MAT_STEEL,
    );
}

/// Periscópio de visão: bloco com face de vidro voltada para `dir_y` (+1 frente, -1 trás).
pub fn periscope(p: Vec3, sc: &mut Scene, c: Vec3, dir_y: f32) {
    sc.add(
        box_sdf(p, c, Vec3::new(0.075, 0.055, 0.045), 0.012),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(c.x, c.y + dir_y * 0.05, c.z + 0.005),
            Vec3::new(0.06, 0.012, 0.028),
            0.004,
        ),
        MAT_OPTICS,
    );
}

/// Farol com carcaça, lente e protetor em arco. `face_y` +1 = dianteiro, -1 = lanterna vermelha.
pub fn lamp(p: Vec3, sc: &mut Scene, c: Vec3, face_y: f32) {
    if culled(p, sc, c, Vec3::new(0.16, 0.16, 0.14)) {
        return;
    }
    sc.add(box_sdf(p, c, Vec3::new(0.08, 0.06, 0.06), 0.02), MAT_METAL);
    let lens_mat = if face_y > 0.0 { MAT_LAMP } else { MAT_LAMP_RED };
    sc.add(
        cyl_sdf(
            p,
            Vec3::new(c.x, c.y + face_y * 0.07, c.z),
            0.04,
            0.012,
            Axis::Y,
            0.005,
        ),
        lens_mat,
    );
    let guard = (box_sdf(
        p,
        Vec3::new(c.x, c.y + face_y * 0.06, c.z + 0.03),
        Vec3::new(0.10, 0.08, 0.065),
        0.03,
    )
    .abs()
        - 0.010)
        .max(c.z - p.z)
        .max(face_y * (c.y - p.y) - 0.02);
    sc.add(guard, MAT_STEEL);
}

/// Bateria de lançadores de fumaça: `count` tubos a partir de `base`, eixo `dir`, passo `step`.
pub fn smoke_launchers(p: Vec3, sc: &mut Scene, base: Vec3, dir: Vec3, step: Vec3, count: usize) {
    let span = step * count as f32;
    let bc = base + span * 0.5 + dir * 0.12;
    let bh = Vec3::new(span.x.abs(), span.y.abs(), span.z.abs()) * 0.5 + Vec3::new(0.3, 0.3, 0.3);
    if culled(p, sc, bc, bh) {
        return;
    }
    let dir = dir.normalize();
    sc.add(
        capsule_sdf(
            p,
            base - dir * 0.02,
            base + step * (count as f32 - 1.0) - dir * 0.02,
            0.05,
        ),
        MAT_METAL,
    );
    for i in 0..count {
        let a = base + step * i as f32;
        sc.add(capsule_sdf(p, a, a + dir * 0.24, 0.048), MAT_METAL);
        sc.add((p - (a + dir * 0.27)).len() - 0.032, MAT_GRILLE);
    }
}

// ---------------------------------------------------------------------------------------
// Armamento e acessórios
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Muzzle {
    Plain,
    Brake,
    /// Freio de boca de dois defletores (artilharia).
    DoubleBaffle,
}

#[derive(Clone, Copy, Debug)]
pub struct BarrelSpec {
    /// Início do tubo (y) no eixo do canhão.
    pub y0: f32,
    pub z: f32,
    pub len: f32,
    pub r: f32,
    pub sleeve: bool,
    pub fume_extractor: bool,
    pub muzzle: Muzzle,
}

/// Tubo do canhão ao longo de +y em x = 0 (o chamador aplica elevação com `rot_x`).
pub fn gun_barrel(p: Vec3, sc: &mut Scene, b: &BarrelSpec) {
    let cy = b.y0 + b.len * 0.5;
    if culled(
        p,
        sc,
        Vec3::new(0.0, cy + 0.2, b.z),
        Vec3::new(b.r * 2.2, b.len * 0.5 + 0.6, b.r * 2.2),
    ) {
        return;
    }
    let tip = b.y0 + b.len;
    let taper = ((p.y - b.y0) / b.len).clamp(0.0, 1.0) * b.r * 0.18;
    let tube = cyl_sdf(p, Vec3::new(0.0, cy, b.z), b.r, b.len * 0.5, Axis::Y, 0.01) + taper;
    let bore = cyl_sdf(p, Vec3::new(0.0, tip, b.z), b.r * 0.5, 0.06, Axis::Y, 0.0);
    sc.add(tube.max(-bore), MAT_METAL);
    if b.sleeve {
        let first = b.y0 + 0.25;
        let pitch = b.len * 0.2;
        let ring_y = p.y - rep_lim(p.y - first - 1.5 * pitch, pitch, 4);
        sc.add(
            cyl_sdf(
                p,
                Vec3::new(0.0, ring_y, b.z),
                b.r * 1.12,
                0.022,
                Axis::Y,
                0.01,
            ),
            MAT_METAL,
        );
    }
    if b.fume_extractor {
        sc.add(
            cyl_sdf(
                p,
                Vec3::new(0.0, b.y0 + b.len * 0.42, b.z),
                b.r * 1.45,
                b.len * 0.07,
                Axis::Y,
                b.r * 0.4,
            ),
            MAT_METAL,
        );
    }
    match b.muzzle {
        Muzzle::Plain => {
            let ring = cyl_sdf(
                p,
                Vec3::new(0.0, tip - 0.04, b.z),
                b.r * 1.08,
                0.05,
                Axis::Y,
                0.01,
            );
            sc.add(ring.max(-bore), MAT_METAL);
        }
        Muzzle::Brake | Muzzle::DoubleBaffle => {
            let (hl, slots) = if b.muzzle == Muzzle::Brake {
                (0.14, 1)
            } else {
                (0.24, 2)
            };
            let c = Vec3::new(0.0, tip + hl - 0.05, b.z);
            let sy = p.y - rep_lim(p.y - c.y, hl * 0.95, slots);
            let window = box_sdf(
                p,
                Vec3::new(0.0, sy, b.z),
                Vec3::new(b.r * 2.0, hl * 0.22, b.r * 0.85),
                0.01,
            );
            let brake = box_sdf(p, c, Vec3::new(b.r * 1.6, hl, b.r * 1.25), b.r * 0.4).max(-window);
            let core = cyl_sdf(p, c, b.r * 0.75, hl, Axis::Y, 0.0);
            sc.add(smin(brake, core, 0.01).max(-bore), MAT_METAL);
        }
    }
}

/// Antena: base cilíndrica e haste fina de altura `h`.
pub fn antenna(p: Vec3, sc: &mut Scene, base: Vec3, h: f32) {
    if culled(
        p,
        sc,
        base + Vec3::new(0.0, 0.0, h * 0.5),
        Vec3::new(0.12, 0.12 + h * 0.08, h * 0.5 + 0.1),
    ) {
        return;
    }
    sc.add(
        cyl_sdf(
            p,
            base + Vec3::new(0.0, 0.0, 0.05),
            0.06,
            0.05,
            Axis::Z,
            0.015,
        ),
        MAT_METAL,
    );
    sc.add(
        capsule_sdf(p, base, base + Vec3::new(0.0, -h * 0.08, h), 0.016),
        MAT_STEEL,
    );
}

/// Cesto de carga: armação vazada com barras (o conteúdo é colocado pelo chamador).
pub fn basket(p: Vec3, sc: &mut Scene, c: Vec3, h: Vec3) {
    if culled(p, sc, c, h + Vec3::new(0.05, 0.05, 0.1)) {
        return;
    }
    let mut shell = (box_sdf(p, c, h, 0.02).abs() - 0.016).max(p.z - (c.z + h.z));
    let win_z = (p.z - c.z).abs() - (h.z - 0.05);
    let carve_rear = (rep(p.x - c.x, 0.24).abs() - 0.09)
        .max(win_z)
        .max((p.x - c.x).abs() - (h.x - 0.07));
    let carve_side = (rep(p.y - c.y, 0.24).abs() - 0.09)
        .max(win_z)
        .max((p.y - c.y).abs() - (h.y - 0.07));
    shell = shell.max(-carve_rear.min(carve_side));
    sc.add(shell, MAT_METAL);
}

/// Manilha de reboque (anel de aço com eixo em x).
pub fn tow_shackle(p: Vec3, sc: &mut Scene, c: Vec3) {
    sc.add(torus_sdf(p, c, 0.07, 0.025, Axis::X), MAT_STEEL);
}

/// Caixa de estiva com junta de tampa marcada.
pub fn stow_box(p: Vec3, sc: &mut Scene, c: Vec3, h: Vec3, mat: u8) {
    let d = box_sdf(p, c, h, 0.025);
    let lid = ((p.z - (c.z + h.z - 0.045)).abs() - 0.008).max(-d - 0.015);
    sc.add(d.max(-lid), mat);
}

/// Ferramenta presa ao deck (cabo + lâmina) entre `a` e `b`.
pub fn tool_on_deck(p: Vec3, sc: &mut Scene, a: Vec3, b: Vec3) {
    sc.add(capsule_sdf(p, a, b, 0.028), MAT_METAL);
    sc.add(box_sdf(p, b, Vec3::new(0.07, 0.10, 0.015), 0.01), MAT_STEEL);
}

/// Painel de equipe (tingível) aplicado sobre uma face.
pub fn team_panel(p: Vec3, sc: &mut Scene, c: Vec3, h: Vec3) {
    sc.add(box_sdf(p, c, h, 0.01), MAT_TEAM);
}
