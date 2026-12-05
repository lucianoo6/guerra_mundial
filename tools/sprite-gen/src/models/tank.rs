//! Carro de combate genérico (design original). x = direita, y = frente, z = cima.
//!
//! Composição de referência para todas as unidades: chassi esteirado (`chassis.rs`) +
//! torre em placas com mantelete, canhão com luva térmica, cúpula, miras, lançadores de
//! fumaça, cesto traseiro e antenas.

use crate::materials::{CamoPalette, MAT_HULL, MAT_METAL, MAT_OPTICS, MAT_STOWAGE};
use crate::models::chassis::{eval_chassis, ChassisSpec, DECK_Z};
use crate::parts::{
    antenna, basket, culled, gun_barrel, hatch, mirror_x, periscope, polytope, seam_x, seam_y,
    smoke_launchers, stow_box, team_panel, BarrelSpec, Muzzle,
};
use crate::sdf::{box_sdf, capsule_sdf, cyl_sdf, hash_f32, hash_range, hash_u32, rep, Axis, Scene};
use crate::vec3::Vec3;

const TURRET_Y: f32 = 0.15;
const ROOF_Z: f32 = 2.28;
const GUN_Z: f32 = 1.88;

#[derive(Clone, Copy, Debug)]
pub struct TankParams {
    pub hull_len: f32,
    pub hull_width: f32,
    pub track_width: f32,
    pub turret_width: f32,
    pub turret_len: f32,
    /// Meio comprimento do tubo (o tubo tem `2 × barrel_len`).
    pub barrel_len: f32,
    pub side_skirts: bool,
    pub muzzle_brake: bool,
    pub road_wheels: usize,
    pub palette: CamoPalette,
}

impl TankParams {
    /// Configuração de referência (carro de combate médio).
    pub const fn reference() -> Self {
        Self {
            hull_len: 3.45,
            hull_width: 1.32,
            track_width: 0.34,
            turret_width: 1.22,
            turret_len: 1.45,
            barrel_len: 1.62,
            side_skirts: true,
            muzzle_brake: false,
            road_wheels: 7,
            palette: CamoPalette::Olive,
        }
    }

    /// Gera uma variante determinística a partir de uma semente explícita.
    pub fn from_seed(seed: u32) -> Self {
        Self {
            hull_len: hash_range(seed, 1, 3.05, 3.65),
            hull_width: hash_range(seed, 2, 1.20, 1.40),
            track_width: hash_range(seed, 3, 0.28, 0.36),
            turret_width: hash_range(seed, 4, 0.98, 1.22),
            turret_len: hash_range(seed, 5, 1.12, 1.45),
            barrel_len: hash_range(seed, 6, 1.45, 2.05),
            side_skirts: hash_f32(seed, 7) > 0.25,
            muzzle_brake: hash_f32(seed, 8) > 0.50,
            road_wheels: if hash_f32(seed, 9) > 0.5 { 7 } else { 6 },
            palette: CamoPalette::from_seed_index(hash_u32(seed ^ 10)),
        }
    }

    pub const fn light() -> Self {
        Self {
            hull_len: 3.05,
            hull_width: 1.20,
            track_width: 0.28,
            turret_width: 0.98,
            turret_len: 1.12,
            barrel_len: 1.48,
            side_skirts: false,
            muzzle_brake: true,
            road_wheels: 6,
            palette: CamoPalette::Olive,
        }
    }

    pub const fn medium() -> Self {
        Self::reference()
    }

    pub const fn heavy() -> Self {
        Self {
            hull_len: 3.65,
            hull_width: 1.40,
            track_width: 0.36,
            turret_width: 1.22,
            turret_len: 1.45,
            barrel_len: 1.98,
            side_skirts: true,
            muzzle_brake: false,
            road_wheels: 7,
            palette: CamoPalette::Olive,
        }
    }

    fn chassis(&self) -> ChassisSpec {
        ChassisSpec {
            len: self.hull_len,
            deck_w: self.hull_width + self.track_width + 0.1,
            track_w: self.track_width,
            road_wheels: self.road_wheels,
            skirts: self.side_skirts,
            engine_front: false,
        }
    }

    fn barrel(&self) -> BarrelSpec {
        BarrelSpec {
            y0: TURRET_Y + self.turret_len + 0.12,
            z: GUN_Z,
            len: self.barrel_len * 2.0,
            r: 0.12,
            sleeve: true,
            fume_extractor: self.muzzle_brake,
            muzzle: if self.muzzle_brake {
                Muzzle::Brake
            } else {
                Muzzle::Plain
            },
        }
    }

    /// Deslocamento em y que centraliza o conjunto (casco + canhão) no pivô do sprite.
    fn center_shift(&self) -> f32 {
        let b = self.barrel();
        let front = b.y0 + b.len + if self.muzzle_brake { 0.3 } else { 0.05 };
        let (rear, _) = self.chassis().y_extent();
        (front + rear) * 0.5
    }
}

/// Casco da torre: placas com frente em cunha, laterais inclinadas e nicho traseiro.
fn turret_shell(q: Vec3, sc: &mut Scene, w: f32, l: f32) {
    let ty = TURRET_Y;
    let mut d = polytope(
        q,
        &[
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, ROOF_Z)),
            (
                Vec3::new(0.0, 0.0, -1.0),
                Vec3::new(0.0, 0.0, DECK_Z + 0.06),
            ),
            (Vec3::new(1.0, 0.0, 0.12), Vec3::new(w, ty, 1.85)),
            (Vec3::new(0.38, 1.0, 0.0), Vec3::new(0.0, ty + l, 1.9)),
            (
                Vec3::new(0.0, 1.0, -0.55),
                Vec3::new(0.0, ty + l - 0.12, 1.55),
            ),
            (
                Vec3::new(0.0, 0.35, 1.0),
                Vec3::new(0.0, ty + l - 0.45, ROOF_Z),
            ),
            (
                Vec3::new(0.0, -1.0, 0.0),
                Vec3::new(0.0, ty - l - 0.30, 1.9),
            ),
            (
                Vec3::new(0.6, -0.8, 0.0),
                Vec3::new(w - 0.18, ty - l - 0.30, 1.9),
            ),
        ],
        0.05,
    );
    d = seam_y(q, d, ty - 0.35);
    d = seam_x(q, d, w - 0.34);
    d = seam_y(q, d, ty + l - 0.62);
    sc.add(d, MAT_HULL);
    sc.add(
        cyl_sdf(
            q,
            Vec3::new(0.0, ty, DECK_Z + 0.04),
            w * 0.92,
            0.05,
            Axis::Z,
            0.02,
        ),
        MAT_METAL,
    );
}

/// Cúpula do comandante com anel de periscópios e tampa.
fn commander_cupola(p: Vec3, sc: &mut Scene, c: Vec3) {
    if culled(
        p,
        sc,
        c + Vec3::new(0.0, 0.0, 0.12),
        Vec3::new(0.42, 0.42, 0.2),
    ) {
        return;
    }
    sc.add(
        cyl_sdf(p, c + Vec3::new(0.0, 0.0, 0.07), 0.34, 0.07, Axis::Z, 0.03),
        MAT_HULL,
    );
    let (dx, dy) = (p.x - c.x, p.y - c.y);
    let rho = (dx * dx + dy * dy).sqrt();
    let a = rep(dy.atan2(dx), std::f32::consts::TAU / 8.0);
    let local = Vec3::new(rho * a.cos(), rho * a.sin(), p.z);
    sc.add(
        box_sdf(
            local,
            Vec3::new(0.30, 0.0, c.z + 0.17),
            Vec3::new(0.04, 0.07, 0.04),
            0.01,
        ),
        MAT_OPTICS,
    );
    sc.add(
        cyl_sdf(p, c + Vec3::new(0.0, 0.0, 0.19), 0.25, 0.035, Axis::Z, 0.02),
        MAT_HULL,
    );
}

/// Mira panorâmica do comandante (poste + cabeça com vidro).
fn panoramic_sight(p: Vec3, sc: &mut Scene, c: Vec3) {
    sc.add(
        cyl_sdf(p, c + Vec3::new(0.0, 0.0, 0.14), 0.09, 0.14, Axis::Z, 0.02),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            c + Vec3::new(0.0, 0.0, 0.34),
            Vec3::new(0.14, 0.12, 0.09),
            0.03,
        ),
        MAT_HULL,
    );
    sc.add(
        box_sdf(
            p,
            c + Vec3::new(0.0, 0.11, 0.35),
            Vec3::new(0.10, 0.02, 0.05),
            0.01,
        ),
        MAT_OPTICS,
    );
}

/// Metralhadora do municiador sobre suporte.
fn loader_mg(p: Vec3, sc: &mut Scene, ty: f32) {
    if culled(
        p,
        sc,
        Vec3::new(0.5, ty + 0.2, ROOF_Z + 0.2),
        Vec3::new(0.15, 0.6, 0.2),
    ) {
        return;
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.50, ty - 0.05, ROOF_Z + 0.27),
            Vec3::new(0.06, 0.16, 0.06),
            0.02,
        ),
        MAT_METAL,
    );
    sc.add(
        capsule_sdf(
            p,
            Vec3::new(0.50, ty + 0.05, ROOF_Z + 0.29),
            Vec3::new(0.50, ty + 0.65, ROOF_Z + 0.29),
            0.022,
        ),
        MAT_METAL,
    );
    sc.add(
        capsule_sdf(
            p,
            Vec3::new(0.50, ty - 0.12, ROOF_Z + 0.04),
            Vec3::new(0.50, ty - 0.05, ROOF_Z + 0.24),
            0.025,
        ),
        MAT_METAL,
    );
}

/// Torre completa com armamento e acessórios.
fn turret(p: Vec3, sc: &mut Scene, cfg: &TankParams) {
    let q = mirror_x(p);
    let w = cfg.turret_width;
    let l = cfg.turret_len;
    let ty = TURRET_Y;
    turret_shell(q, sc, w, l);

    // Mantelete, porta da coaxial e canhão
    let front = ty + l;
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, front + 0.02, GUN_Z),
            Vec3::new(0.30, 0.16, 0.22),
            0.06,
        ),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            q,
            Vec3::new(0.30, front + 0.10, GUN_Z + 0.04),
            Vec3::new(0.04, 0.04, 0.04),
            0.01,
        ),
        MAT_OPTICS,
    );
    gun_barrel(p, sc, &cfg.barrel());

    // Teto: cúpula, mira panorâmica, mira do atirador, escotilha do municiador
    commander_cupola(p, sc, Vec3::new(-0.48, ty - 0.30, ROOF_Z));
    panoramic_sight(p, sc, Vec3::new(-0.78, ty + 0.55, ROOF_Z));
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.52, front - 0.62, ROOF_Z + 0.08),
            Vec3::new(0.20, 0.22, 0.10),
            0.04,
        ),
        MAT_HULL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.52, front - 0.41, ROOF_Z + 0.09),
            Vec3::new(0.15, 0.02, 0.06),
            0.01,
        ),
        MAT_OPTICS,
    );
    hatch(p, sc, Vec3::new(0.50, ty - 0.35, ROOF_Z), 0.26);
    loader_mg(p, sc, ty);
    periscope(p, sc, Vec3::new(0.15, ty - 0.05, ROOF_Z + 0.04), 1.0);

    // Lançadores de fumaça nas laterais (espelhados)
    smoke_launchers(
        q,
        sc,
        Vec3::new(w - 0.05, ty - 0.20, 2.08),
        Vec3::new(0.55, 0.35, 0.75),
        Vec3::new(0.0, -0.14, 0.0),
        4,
    );

    // Cesto traseiro com carga
    let by = ty - l - 0.60;
    basket(
        p,
        sc,
        Vec3::new(0.0, by, 1.98),
        Vec3::new(w - 0.22, 0.30, 0.20),
    );
    if !culled(p, sc, Vec3::new(0.0, by, 1.98), Vec3::new(w, 0.32, 0.25)) {
        stow_box(
            p,
            sc,
            Vec3::new(0.45, by, 1.95),
            Vec3::new(0.28, 0.20, 0.14),
            MAT_STOWAGE,
        );
        sc.add(
            cyl_sdf(p, Vec3::new(-0.35, by, 1.98), 0.15, 0.36, Axis::X, 0.06),
            MAT_STOWAGE,
        );
    }

    // Antenas nos cantos traseiros e painéis de equipe (laterais + teto)
    antenna(q, sc, Vec3::new(w - 0.28, ty - l - 0.10, ROOF_Z), 1.25);
    team_panel(
        q,
        sc,
        Vec3::new(w - 0.005, ty - 0.25, 1.95),
        Vec3::new(0.022, 0.50, 0.10),
    );
    team_panel(
        p,
        sc,
        Vec3::new(0.0, ty - l + 0.05, ROOF_Z + 0.008),
        Vec3::new(0.32, 0.16, 0.012),
    );
}

pub fn eval_tank(p: Vec3, sc: &mut Scene, cfg: TankParams) {
    let p = Vec3::new(p.x, p.y + cfg.center_shift(), p.z);
    let ch = cfg.chassis();
    let b = cfg.barrel();
    let (rear, _) = ch.y_extent();
    let front = b.y0 + b.len + 0.4;
    let bound = box_sdf(
        p,
        Vec3::new(0.0, (front + rear) * 0.5, 1.6),
        Vec3::new(ch.deck_w + 0.3, (front - rear) * 0.5 + 0.1, 1.75),
        0.0,
    );
    if bound > 0.4 {
        sc.add(bound, MAT_HULL);
        return;
    }
    // Torre primeiro: aproxima `sc.d` cedo e acelera o descarte dos demais grupos
    turret(p, sc, &cfg);
    eval_chassis(p, sc, &ch);
}
