//! Obus autopropulsado esteirado genérico: chassi do carro de combate (motor à frente),
//! torre grande recuada e tubo longo elevado com freio de boca de dois defletores.

use crate::materials::{CamoPalette, MAT_HULL, MAT_METAL, MAT_OPTICS, MAT_STOWAGE};
use crate::models::chassis::{eval_chassis, ChassisSpec, DECK_Z};
use crate::parts::{
    antenna, culled, gun_barrel, hatch, mirror_x, periscope, polytope, seam_x, seam_y,
    smoke_launchers, stow_box, team_panel, BarrelSpec, Muzzle,
};
use crate::sdf::{
    box_sdf, capsule_sdf, cyl_sdf, hash_f32, hash_range, hash_u32, rot_x, Axis, Scene,
};
use crate::vec3::Vec3;

const TURRET_Y: f32 = -1.0;
const TURRET_HALF_LEN: f32 = 1.75;
const TURRET_TOP: f32 = 2.72;
const TRUNNION_Z: f32 = 2.30;
/// Fração de `barrel_len` usada como comprimento total do tubo.
const BARREL_SCALE: f32 = 1.6;

#[derive(Clone, Copy, Debug)]
pub struct ArtilleryParams {
    pub hull_len: f32,
    pub turret_width: f32,
    pub barrel_len: f32,
    /// Elevação do tubo (negativo = boca para cima, convenção de `rot_x`).
    pub barrel_elev_rad: f32,
    pub muzzle_brake: bool,
    pub palette: CamoPalette,
}

impl ArtilleryParams {
    /// Configuração de referência (obus médio).
    pub const fn reference() -> Self {
        Self {
            hull_len: 3.30,
            turret_width: 1.42,
            barrel_len: 3.10,
            barrel_elev_rad: -0.30,
            muzzle_brake: true,
            palette: CamoPalette::Olive,
        }
    }

    pub fn from_seed(seed: u32) -> Self {
        Self {
            hull_len: hash_range(seed, 21, 3.05, 3.50),
            turret_width: hash_range(seed, 22, 1.30, 1.52),
            barrel_len: hash_range(seed, 23, 2.65, 3.45),
            barrel_elev_rad: hash_range(seed, 24, -0.40, -0.22),
            muzzle_brake: hash_f32(seed, 25) > 0.20,
            palette: CamoPalette::from_seed_index(hash_u32(seed ^ 26)),
        }
    }

    pub const fn light() -> Self {
        Self {
            hull_len: 3.05,
            turret_width: 1.30,
            barrel_len: 2.65,
            barrel_elev_rad: -0.26,
            muzzle_brake: true,
            palette: CamoPalette::Olive,
        }
    }

    pub const fn medium() -> Self {
        Self::reference()
    }

    pub const fn heavy() -> Self {
        Self {
            hull_len: 3.50,
            turret_width: 1.52,
            barrel_len: 3.40,
            barrel_elev_rad: -0.36,
            muzzle_brake: true,
            palette: CamoPalette::Olive,
        }
    }

    fn chassis(&self) -> ChassisSpec {
        ChassisSpec {
            len: self.hull_len,
            deck_w: 1.72,
            track_w: 0.33,
            road_wheels: 7,
            skirts: true,
            engine_front: true,
        }
    }

    fn trunnion_y(&self) -> f32 {
        TURRET_Y + TURRET_HALF_LEN - 0.05
    }

    fn barrel(&self) -> BarrelSpec {
        BarrelSpec {
            y0: self.trunnion_y() + 0.30,
            z: TRUNNION_Z,
            len: self.barrel_len * BARREL_SCALE,
            r: 0.13,
            sleeve: false,
            fume_extractor: true,
            muzzle: if self.muzzle_brake {
                Muzzle::DoubleBaffle
            } else {
                Muzzle::Plain
            },
        }
    }

    /// Ponta do tubo em (y, z) já com a elevação aplicada.
    fn muzzle_tip(&self) -> (f32, f32) {
        let b = self.barrel();
        let reach = b.y0 - self.trunnion_y() + b.len + 0.45;
        let ang = -self.barrel_elev_rad;
        (
            self.trunnion_y() + reach * ang.cos(),
            TRUNNION_Z + reach * ang.sin(),
        )
    }

    fn center_shift(&self) -> f32 {
        let (front, _) = self.muzzle_tip();
        let (rear, _) = self.chassis().y_extent();
        (front + rear) * 0.5
    }
}

/// Casco da torre em placas, com porta lateral marcada.
fn turret_shell(q: Vec3, sc: &mut Scene, w: f32) {
    let ty = TURRET_Y;
    let l = TURRET_HALF_LEN;
    let mut d = polytope(
        q,
        &[
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, TURRET_TOP)),
            (
                Vec3::new(0.0, 0.0, -1.0),
                Vec3::new(0.0, 0.0, DECK_Z + 0.05),
            ),
            (Vec3::new(1.0, 0.0, 0.10), Vec3::new(w, ty, 2.1)),
            (Vec3::new(0.0, 1.0, 0.30), Vec3::new(0.0, ty + l, 2.1)),
            (Vec3::new(0.55, 0.85, 0.0), Vec3::new(w - 0.35, ty + l, 2.1)),
            (
                Vec3::new(0.0, 0.45, 1.0),
                Vec3::new(0.0, ty + l - 0.55, TURRET_TOP),
            ),
            (Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, ty - l, 2.1)),
            (Vec3::new(0.7, -0.7, 0.0), Vec3::new(w - 0.2, ty - l, 2.1)),
        ],
        0.06,
    );
    d = seam_y(q, d, ty - 0.35);
    d = seam_y(q, d, ty + 0.75);
    d = seam_x(q, d, w - 0.40);
    let door = ((q.y - (ty - 0.95)).abs() - 0.38).max((q.z - 2.05).abs() - 0.42);
    let outline = (door.abs() - 0.012).max(-(q.x - (w - 0.06)));
    sc.add(d.max(-outline), MAT_HULL);
}

/// Berço, recuperadores e tubo elevado.
fn gun(p: Vec3, sc: &mut Scene, cfg: &ArtilleryParams) {
    let ty = cfg.trunnion_y();
    let pivot = Vec3::new(0.0, ty, TRUNNION_Z);
    let g = rot_x(p, pivot, cfg.barrel_elev_rad);
    sc.add(
        box_sdf(
            g,
            Vec3::new(0.0, ty + 0.05, TRUNNION_Z),
            Vec3::new(0.42, 0.30, 0.30),
            0.08,
        ),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(
            g,
            Vec3::new(0.0, ty + 0.62, TRUNNION_Z + 0.24),
            0.08,
            0.40,
            Axis::Y,
            0.03,
        ),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(
            g,
            Vec3::new(0.0, ty + 0.62, TRUNNION_Z - 0.22),
            0.08,
            0.40,
            Axis::Y,
            0.03,
        ),
        MAT_METAL,
    );
    gun_barrel(g, sc, &cfg.barrel());
}

/// Metralhadora sobre a escotilha esquerda.
fn roof_mg(p: Vec3, sc: &mut Scene, ty: f32) {
    if culled(
        p,
        sc,
        Vec3::new(-0.62, ty + 0.25, TURRET_TOP + 0.3),
        Vec3::new(0.15, 0.6, 0.2),
    ) {
        return;
    }
    sc.add(
        capsule_sdf(
            p,
            Vec3::new(-0.62, ty - 0.05, TURRET_TOP + 0.30),
            Vec3::new(-0.62, ty + 0.65, TURRET_TOP + 0.30),
            0.022,
        ),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-0.62, ty - 0.02, TURRET_TOP + 0.27),
            Vec3::new(0.06, 0.16, 0.06),
            0.02,
        ),
        MAT_METAL,
    );
}

/// Acessórios de teto: escotilhas, periscópios, mira, metralhadora, estiva e antenas.
fn turret_roof(p: Vec3, q: Vec3, sc: &mut Scene, w: f32) {
    let ty = TURRET_Y;
    hatch(p, sc, Vec3::new(-0.62, ty - 0.20, TURRET_TOP), 0.28);
    hatch(p, sc, Vec3::new(0.62, ty - 0.55, TURRET_TOP), 0.26);
    hatch(p, sc, Vec3::new(0.0, ty - 1.20, TURRET_TOP), 0.22);
    for i in 0..3 {
        periscope(
            p,
            sc,
            Vec3::new(-0.80 + 0.18 * i as f32, ty + 0.25, TURRET_TOP + 0.04),
            1.0,
        );
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.60, ty + 0.40, TURRET_TOP + 0.10),
            Vec3::new(0.18, 0.20, 0.11),
            0.04,
        ),
        MAT_HULL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.60, ty + 0.60, TURRET_TOP + 0.11),
            Vec3::new(0.13, 0.02, 0.06),
            0.01,
        ),
        MAT_OPTICS,
    );
    roof_mg(p, sc, ty);
    smoke_launchers(
        q,
        sc,
        Vec3::new(w - 0.25, ty + TURRET_HALF_LEN - 0.35, 2.45),
        Vec3::new(0.55, 0.55, 0.60),
        Vec3::new(0.12, -0.12, 0.0),
        4,
    );
    stow_box(
        p,
        sc,
        Vec3::new(0.0, ty - TURRET_HALF_LEN - 0.20, 2.15),
        Vec3::new(w - 0.35, 0.18, 0.22),
        MAT_STOWAGE,
    );
    antenna(
        q,
        sc,
        Vec3::new(w - 0.30, ty - TURRET_HALF_LEN + 0.25, TURRET_TOP),
        1.25,
    );
    team_panel(
        q,
        sc,
        Vec3::new(w - 0.03, ty + 0.10, 2.25),
        Vec3::new(0.022, 0.55, 0.12),
    );
    team_panel(
        p,
        sc,
        Vec3::new(0.30, ty - 1.25, TURRET_TOP + 0.008),
        Vec3::new(0.26, 0.20, 0.012),
    );
}

pub fn eval_artillery(p: Vec3, sc: &mut Scene, cfg: ArtilleryParams) {
    let p = Vec3::new(p.x, p.y + cfg.center_shift(), p.z);
    let ch = cfg.chassis();
    let (front, top) = cfg.muzzle_tip();
    let (rear, _) = ch.y_extent();
    let bound = box_sdf(
        p,
        Vec3::new(0.0, (front + rear) * 0.5, (top + 0.5) * 0.5),
        Vec3::new(
            ch.deck_w + 0.35,
            (front - rear) * 0.5 + 0.2,
            (top + 0.5) * 0.5 + 0.1,
        ),
        0.0,
    );
    if bound > 0.4 {
        sc.add(bound, MAT_HULL);
        return;
    }
    let q = mirror_x(p);
    let w = cfg.turret_width;
    turret_shell(q, sc, w);
    gun(p, sc, &cfg);
    turret_roof(p, q, sc, w);
    eval_chassis(p, sc, &ch);
}
