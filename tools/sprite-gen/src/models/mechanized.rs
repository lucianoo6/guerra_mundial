//! Veículo blindado sobre rodas (6x6 / 8x8) genérico com torre de canhão automático.
//!
//! Segue o mesmo modelo dos carros de combate: casco em placas inclinadas com juntas,
//! rodas detalhadas do kit (`parts.rs`), torre em placas com armamento, óticas,
//! lançadores de fumaça, escotilhas, faróis, antenas e painéis de equipe.

use crate::materials::{CamoPalette, MAT_GRILLE, MAT_HULL, MAT_METAL, MAT_OPTICS, MAT_STOWAGE};
use crate::parts::{
    antenna, culled, gun_barrel, hatch, lamp, mirror_x, periscope, polytope, seam_x, seam_y,
    smoke_launchers, stow_box, team_panel, tire_wheel, tool_on_deck, tow_shackle, BarrelSpec,
    Muzzle,
};
use crate::sdf::{box_sdf, cyl_sdf, hash_f32, hash_range, hash_u32, rep_lim, Axis, Scene};
use crate::vec3::Vec3;

const ROOF_Z: f32 = 2.02;
const TURRET_Y: f32 = 0.35;
const TURRET_TOP: f32 = 2.50;
const WHEEL_R: f32 = 0.55;

#[derive(Clone, Copy, Debug)]
pub struct MechanizedParams {
    pub hull_len: f32,
    pub hull_width: f32,
    pub turret_width: f32,
    /// Meio comprimento do tubo do canhão automático.
    pub barrel_len: f32,
    pub axles: usize,
    pub palette: CamoPalette,
}

impl MechanizedParams {
    /// Configuração de referência (8x8 médio).
    pub const fn reference() -> Self {
        Self {
            hull_len: 3.45,
            hull_width: 1.38,
            turret_width: 0.80,
            barrel_len: 1.00,
            axles: 4,
            palette: CamoPalette::Olive,
        }
    }

    pub fn from_seed(seed: u32) -> Self {
        Self {
            hull_len: hash_range(seed, 11, 3.05, 3.65),
            hull_width: hash_range(seed, 12, 1.26, 1.44),
            turret_width: hash_range(seed, 13, 0.66, 0.90),
            barrel_len: hash_range(seed, 14, 0.85, 1.25),
            axles: if hash_f32(seed, 15) > 0.35 { 4 } else { 3 },
            palette: CamoPalette::from_seed_index(hash_u32(seed ^ 16)),
        }
    }

    pub const fn light() -> Self {
        Self {
            hull_len: 3.05,
            hull_width: 1.28,
            turret_width: 0.68,
            barrel_len: 0.85,
            axles: 3,
            palette: CamoPalette::Olive,
        }
    }

    pub const fn medium() -> Self {
        Self::reference()
    }

    pub const fn heavy() -> Self {
        Self {
            hull_len: 3.65,
            hull_width: 1.44,
            turret_width: 0.90,
            barrel_len: 1.25,
            axles: 4,
            palette: CamoPalette::Olive,
        }
    }

    fn barrel(&self) -> BarrelSpec {
        BarrelSpec {
            y0: TURRET_Y + 0.95,
            z: 2.26,
            len: self.barrel_len * 2.0,
            r: 0.065,
            sleeve: false,
            fume_extractor: false,
            muzzle: Muzzle::Brake,
        }
    }

    /// Posições dos eixos (agrupados em pares no 8x8, como nos veículos reais).
    fn axle_ys(&self) -> ([f32; 4], usize) {
        let axles = self.axles.clamp(3, 4);
        let span = self.hull_len - 0.95;
        let mut ys = [0.0f32; 4];
        for (i, slot) in ys.iter_mut().take(axles).enumerate() {
            let frac = i as f32 / (axles - 1) as f32;
            let bias = if axles == 4 {
                [0.10, -0.12, 0.12, -0.10][i]
            } else {
                0.0
            };
            *slot = -span + frac * (2.0 * span) + bias;
        }
        (ys, axles)
    }

    fn center_shift(&self) -> f32 {
        let b = self.barrel();
        let front = (b.y0 + b.len + 0.2).max(self.hull_len + 0.2);
        let rear = -(self.hull_len + 0.15);
        (front + rear) * 0.5
    }
}

/// Casco: corpo inferior com proa inclinada e superestrutura com laterais inclinadas.
fn hull(q: Vec3, sc: &mut Scene, cfg: &MechanizedParams) {
    let l = cfg.hull_len;
    let w = cfg.hull_width;
    let lower = polytope(
        q,
        &[
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, 1.25)),
            (Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, 0.50)),
            (Vec3::new(1.0, 0.0, -0.25), Vec3::new(w - 0.40, 0.0, 0.9)),
            (Vec3::new(0.0, 0.8, -0.6), Vec3::new(0.0, l - 0.10, 0.95)),
            (Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, -l, 0.9)),
        ],
        0.05,
    );
    let mut upper = polytope(
        q,
        &[
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, ROOF_Z)),
            (Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, 1.18)),
            (Vec3::new(1.0, 0.0, 0.18), Vec3::new(w, 0.0, 1.30)),
            (Vec3::new(0.0, 0.55, 1.0), Vec3::new(0.0, l - 1.55, ROOF_Z)),
            (Vec3::new(0.0, 1.0, 0.15), Vec3::new(0.0, l + 0.05, 1.2)),
            (Vec3::new(0.0, -1.0, 0.06), Vec3::new(0.0, -l, 1.5)),
            (Vec3::new(0.6, 0.6, 0.0), Vec3::new(w - 0.25, l, 1.5)),
        ],
        0.06,
    );
    upper = seam_y(q, upper, l - 1.55);
    upper = seam_y(q, upper, -0.6);
    upper = seam_x(q, upper, w - 0.42);
    // Porta-rampa traseira: contorno marcado na placa de trás
    let ramp = (q.x.abs() - 0.72).max((q.z - 1.25).abs() - 0.62);
    let ramp_outline = (ramp.abs() - 0.012).max(q.y - (-l + 0.05));
    upper = upper.max(-ramp_outline);
    sc.add(lower.min(upper), MAT_HULL);
}

/// Rodas com semieixos (ponto espelhado).
fn running_gear(q: Vec3, sc: &mut Scene, cfg: &MechanizedParams) {
    let (ys, axles) = cfg.axle_ys();
    let wx = cfg.hull_width - 0.24;
    if culled(
        q,
        sc,
        Vec3::new(wx, 0.0, WHEEL_R),
        Vec3::new(0.32, cfg.hull_len, WHEEL_R + 0.1),
    ) {
        return;
    }
    // Eixo mais próximo (o espaçamento é irregular)
    let wy = ys.iter().take(axles).copied().fold(ys[0], |best, y| {
        if (q.y - y).abs() < (q.y - best).abs() {
            y
        } else {
            best
        }
    });
    tire_wheel(q, sc, Vec3::new(wx, wy, WHEEL_R), WHEEL_R, 0.20);
    sc.add(
        cyl_sdf(
            q,
            Vec3::new(wx - 0.30, wy, WHEEL_R),
            0.09,
            0.14,
            Axis::X,
            0.02,
        ),
        MAT_METAL,
    );
}

/// Detalhes de casco: escotilhas, periscópios, faróis, blocos de visão, estiva, exaustão.
fn hull_details(p: Vec3, q: Vec3, sc: &mut Scene, cfg: &MechanizedParams) {
    let l = cfg.hull_len;
    let w = cfg.hull_width;

    // Motorista (frente esquerda) com periscópios
    hatch(p, sc, Vec3::new(-0.62, l - 1.95, ROOF_Z), 0.25);
    for i in 0..3 {
        periscope(
            p,
            sc,
            Vec3::new(-0.78 + 0.16 * i as f32, l - 1.62, ROOF_Z + 0.03),
            1.0,
        );
    }
    // Escotilhas traseiras da tropa
    hatch(q, sc, Vec3::new(0.52, -l + 0.95, ROOF_Z), 0.27);
    // Grade do motor (frente direita)
    if !culled(
        p,
        sc,
        Vec3::new(0.6, l - 2.0, ROOF_Z + 0.03),
        Vec3::new(0.45, 0.45, 0.08),
    ) {
        sc.add(
            box_sdf(
                p,
                Vec3::new(0.60, l - 2.0, ROOF_Z),
                Vec3::new(0.36, 0.38, 0.03),
                0.01,
            ),
            MAT_GRILLE,
        );
        let ly = rep_lim(p.y - (l - 2.0), 0.10, 7);
        sc.add(
            box_sdf(
                Vec3::new(p.x, ly, p.z),
                Vec3::new(0.60, 0.0, ROOF_Z + 0.03),
                Vec3::new(0.33, 0.022, 0.018),
                0.005,
            ),
            MAT_METAL,
        );
    }
    // Faróis e manilhas na proa, lanternas traseiras
    lamp(q, sc, Vec3::new(w - 0.45, l - 0.02, 1.42), 1.0);
    tow_shackle(q, sc, Vec3::new(0.55, l - 0.02, 0.88));
    lamp(q, sc, Vec3::new(w - 0.25, -l - 0.05, 1.60), -1.0);
    // Blocos de visão nas laterais da superestrutura
    if !culled(
        q,
        sc,
        Vec3::new(w - 0.1, -1.0, 1.65),
        Vec3::new(0.12, 1.2, 0.12),
    ) {
        let ly = rep_lim(q.y + 1.0, 0.75, 3);
        sc.add(
            box_sdf(
                Vec3::new(q.x, ly, q.z),
                Vec3::new(w - 0.13, 0.0, 1.66),
                Vec3::new(0.04, 0.10, 0.05),
                0.01,
            ),
            MAT_OPTICS,
        );
    }
    // Estiva lateral, ferramenta sobre o teto, exaustão e antenas
    stow_box(
        q,
        sc,
        Vec3::new(w - 0.30, -l + 2.15, ROOF_Z + 0.10),
        Vec3::new(0.18, 0.40, 0.10),
        MAT_HULL,
    );
    tool_on_deck(
        p,
        sc,
        Vec3::new(0.95, -0.4, ROOF_Z + 0.03),
        Vec3::new(0.95, 0.9, ROOF_Z + 0.03),
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(w - 0.07, l - 2.2, 1.70),
            Vec3::new(0.06, 0.28, 0.10),
            0.02,
        ),
        MAT_GRILLE,
    );
    antenna(q, sc, Vec3::new(w - 0.35, -l + 0.30, ROOF_Z), 1.20);
}

/// Miras do atirador (fixa) e do comandante (independente, sobre poste).
fn turret_sights(p: Vec3, sc: &mut Scene, ty: f32) {
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.32, ty + 0.35, TURRET_TOP + 0.08),
            Vec3::new(0.14, 0.15, 0.09),
            0.03,
        ),
        MAT_HULL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.32, ty + 0.50, TURRET_TOP + 0.09),
            Vec3::new(0.10, 0.02, 0.05),
            0.01,
        ),
        MAT_OPTICS,
    );
    sc.add(
        cyl_sdf(
            p,
            Vec3::new(-0.35, ty - 0.45, TURRET_TOP + 0.12),
            0.08,
            0.12,
            Axis::Z,
            0.02,
        ),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-0.35, ty - 0.45, TURRET_TOP + 0.28),
            Vec3::new(0.13, 0.11, 0.08),
            0.03,
        ),
        MAT_HULL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-0.35, ty - 0.35, TURRET_TOP + 0.29),
            Vec3::new(0.09, 0.02, 0.045),
            0.01,
        ),
        MAT_OPTICS,
    );
}

/// Torre de dois tripulantes com canhão automático, lançador de mísseis e óticas.
fn turret(p: Vec3, q: Vec3, sc: &mut Scene, cfg: &MechanizedParams) {
    let w = cfg.turret_width;
    let ty = TURRET_Y;
    let d = polytope(
        q,
        &[
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, TURRET_TOP)),
            (Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, ROOF_Z)),
            (Vec3::new(1.0, 0.0, 0.25), Vec3::new(w, ty, 2.2)),
            (Vec3::new(0.45, 1.0, 0.0), Vec3::new(0.0, ty + 0.95, 2.2)),
            (
                Vec3::new(0.0, 0.6, 1.0),
                Vec3::new(0.0, ty + 0.55, TURRET_TOP),
            ),
            (Vec3::new(0.0, -1.0, 0.1), Vec3::new(0.0, ty - 1.0, 2.2)),
        ],
        0.05,
    );
    sc.add(seam_y(q, d, ty - 0.2), MAT_HULL);
    sc.add(
        cyl_sdf(
            p,
            Vec3::new(0.0, ty, ROOF_Z + 0.03),
            w * 1.05,
            0.04,
            Axis::Z,
            0.02,
        ),
        MAT_METAL,
    );
    // Mantelete + canhão automático + caixa de alimentação
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, ty + 0.98, 2.26),
            Vec3::new(0.16, 0.12, 0.13),
            0.04,
        ),
        MAT_METAL,
    );
    gun_barrel(p, sc, &cfg.barrel());
    stow_box(
        p,
        sc,
        Vec3::new(-w - 0.10, ty + 0.15, 2.22),
        Vec3::new(0.12, 0.38, 0.14),
        MAT_METAL,
    );
    // Lançador de mísseis à direita
    if !culled(
        p,
        sc,
        Vec3::new(w + 0.22, ty - 0.1, 2.42),
        Vec3::new(0.2, 0.7, 0.2),
    ) {
        sc.add(
            box_sdf(
                p,
                Vec3::new(w + 0.22, ty - 0.1, 2.42),
                Vec3::new(0.13, 0.62, 0.13),
                0.03,
            ),
            MAT_HULL,
        );
        sc.add(
            box_sdf(
                p,
                Vec3::new(w + 0.22, ty + 0.53, 2.42),
                Vec3::new(0.10, 0.02, 0.10),
                0.02,
            ),
            MAT_GRILLE,
        );
    }
    turret_sights(p, sc, ty);
    hatch(p, sc, Vec3::new(-0.30, ty - 0.10, TURRET_TOP), 0.20);
    smoke_launchers(
        q,
        sc,
        Vec3::new(w - 0.02, ty - 0.55, 2.30),
        Vec3::new(0.6, 0.3, 0.7),
        Vec3::new(0.0, -0.13, 0.0),
        3,
    );
    stow_box(
        p,
        sc,
        Vec3::new(0.0, ty - 1.08, 2.20),
        Vec3::new(w * 0.7, 0.12, 0.14),
        MAT_STOWAGE,
    );
    team_panel(
        q,
        sc,
        Vec3::new(w - 0.02, ty + 0.05, 2.22),
        Vec3::new(0.022, 0.40, 0.08),
    );
    team_panel(
        p,
        sc,
        Vec3::new(0.25, ty - 0.55, TURRET_TOP + 0.008),
        Vec3::new(0.22, 0.14, 0.012),
    );
}

pub fn eval_mechanized(p: Vec3, sc: &mut Scene, cfg: MechanizedParams) {
    let p = Vec3::new(p.x, p.y + cfg.center_shift(), p.z);
    let b = cfg.barrel();
    let front = (b.y0 + b.len + 0.4).max(cfg.hull_len + 0.3);
    let rear = -(cfg.hull_len + 0.3);
    let bound = box_sdf(
        p,
        Vec3::new(0.0, (front + rear) * 0.5, 1.6),
        Vec3::new(cfg.hull_width + 0.35, (front - rear) * 0.5 + 0.1, 1.75),
        0.0,
    );
    if bound > 0.4 {
        sc.add(bound, MAT_HULL);
        return;
    }
    let q = mirror_x(p);
    turret(p, q, sc, &cfg);
    hull(q, sc, &cfg);
    running_gear(q, sc, &cfg);
    hull_details(p, q, sc, &cfg);
}
