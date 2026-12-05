//! Chassi esteirado compartilhado (o "modelo dos tanques"): esteiras completas, saias,
//! casco em placas inclinadas e detalhes de deck. Usado pelo carro de combate e pelo obus.

use crate::materials::{MAT_GRILLE, MAT_HULL, MAT_STOWAGE};
use crate::parts::{
    culled, engine_grille, hatch, lamp, mirror_x, periscope, polytope, seam_x, seam_y, side_skirt,
    stow_box, tool_on_deck, tow_shackle, track_assembly, SkirtSpec, TrackSpec,
};
use crate::sdf::{box_sdf, Scene};
use crate::vec3::Vec3;

/// Altura do deck superior do casco (topo das placas).
pub const DECK_Z: f32 = 1.40;

#[derive(Clone, Copy, Debug)]
pub struct ChassisSpec {
    /// Meio comprimento do casco.
    pub len: f32,
    /// Meia largura do deck (inclui para-lamas sobre as esteiras).
    pub deck_w: f32,
    /// Meia largura da esteira.
    pub track_w: f32,
    pub road_wheels: usize,
    pub skirts: bool,
    /// Motor à frente (obus) em vez de atrás (carro de combate).
    pub engine_front: bool,
}

impl ChassisSpec {
    fn track(&self) -> TrackSpec {
        let idler_y = self.len - 0.15;
        let sprocket_y = -(self.len - 0.25);
        TrackSpec {
            x: self.deck_w - self.track_w,
            half_w: self.track_w,
            idler_y,
            idler_z: 0.60,
            idler_r: 0.32,
            sprocket_y,
            sprocket_z: 0.64,
            sprocket_r: 0.36,
            wheel_r: 0.33,
            wheels: self.road_wheels,
            wheel_y0: sprocket_y + 0.72,
            wheel_y1: idler_y - 0.66,
            return_rollers: if self.skirts { 0 } else { 3 },
            thick: 0.08,
            pitch: 0.17,
        }
    }

    /// Extensão longitudinal do chassi (traseira, frente) para enquadramento.
    pub fn y_extent(&self) -> (f32, f32) {
        (-(self.len + 0.3), self.len + 0.35)
    }
}

/// Casco: corpo inferior entre as esteiras + deck largo com glacis e placa traseira.
fn hull_body(q: Vec3, sc: &mut Scene, c: &ChassisSpec) {
    let l = c.len;
    let inner_w = c.deck_w - 2.0 * c.track_w - 0.03;
    let lower = polytope(
        q,
        &[
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, 1.10)),
            (Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, 0.40)),
            (Vec3::new(1.0, 0.0, 0.0), Vec3::new(inner_w, 0.0, 0.0)),
            (Vec3::new(0.0, 0.75, -0.60), Vec3::new(0.0, l + 0.20, 1.15)),
            (Vec3::new(0.0, -1.0, -0.25), Vec3::new(0.0, -l + 0.05, 0.9)),
        ],
        0.04,
    );
    let mut deck = polytope(
        q,
        &[
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, DECK_Z)),
            (Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 0.0, 1.02)),
            (Vec3::new(1.0, 0.0, 0.08), Vec3::new(c.deck_w, 0.0, 1.3)),
            (Vec3::new(0.0, 0.30, 1.25), Vec3::new(0.0, l - 1.0, DECK_Z)),
            (Vec3::new(0.0, 0.75, -0.60), Vec3::new(0.0, l + 0.20, 1.15)),
            (Vec3::new(0.0, -1.0, 0.12), Vec3::new(0.0, -l - 0.05, 1.3)),
        ],
        0.05,
    );
    // Juntas de painéis: para-lamas, divisão motor/combate e início do glacis
    deck = seam_x(q, deck, c.deck_w - 2.0 * c.track_w + 0.02);
    let engine_split = if c.engine_front { l - 2.1 } else { -l + 1.95 };
    deck = seam_y(q, deck, engine_split);
    deck = seam_y(q, deck, l - 1.0);
    sc.add(lower.min(deck), MAT_HULL);
}

/// Detalhes do deck: grades, escotilha do motorista, faróis, ferramentas, manilhas, lanternas.
fn deck_details(p: Vec3, q: Vec3, sc: &mut Scene, c: &ChassisSpec) {
    let l = c.len;
    let w = c.deck_w;

    let (gy, driver_y, driver_x) = if c.engine_front {
        (l - 1.05, l - 2.2, -0.62)
    } else {
        (-l + 0.95, l - 1.25, 0.50)
    };
    // Grades do motor (par simétrico) e tampa de acesso central
    engine_grille(q, sc, Vec3::new(0.55, gy, DECK_Z), 0.42, 0.68, 0.11);
    stow_box(
        p,
        sc,
        Vec3::new(0.0, gy, DECK_Z + 0.015),
        Vec3::new(0.10, 0.62, 0.03),
        MAT_HULL,
    );

    // Escotilha do motorista e periscópios
    hatch(p, sc, Vec3::new(driver_x, driver_y, DECK_Z), 0.25);
    if !culled(
        p,
        sc,
        Vec3::new(driver_x, driver_y + 0.36, DECK_Z + 0.04),
        Vec3::new(0.3, 0.1, 0.08),
    ) {
        for i in 0..3 {
            periscope(
                p,
                sc,
                Vec3::new(
                    driver_x - 0.16 + 0.16 * i as f32,
                    driver_y + 0.36,
                    DECK_Z + 0.04,
                ),
                1.0,
            );
        }
    }

    // Faróis sobre o glacis e manilhas dianteiras
    let glacis_z = DECK_Z - 0.95 * 0.30 / 1.25;
    lamp(q, sc, Vec3::new(w - 0.28, l - 0.05, glacis_z + 0.08), 1.0);
    tow_shackle(q, sc, Vec3::new(0.62, l + 0.06, 0.88));

    // Traseira: lanternas, grade de exaustão e manilhas
    lamp(q, sc, Vec3::new(w - 0.22, -l - 0.08, DECK_Z - 0.16), -1.0);
    if !culled(
        q,
        sc,
        Vec3::new(0.7, -l - 0.06, 1.18),
        Vec3::new(0.42, 0.1, 0.2),
    ) {
        sc.add(
            box_sdf(
                q,
                Vec3::new(0.70, -l - 0.06, 1.18),
                Vec3::new(0.34, 0.035, 0.10),
                0.02,
            ),
            MAT_GRILLE,
        );
        let frame = box_sdf(
            q,
            Vec3::new(0.70, -l - 0.07, 1.18),
            Vec3::new(0.38, 0.03, 0.13),
            0.02,
        )
        .max(-box_sdf(
            q,
            Vec3::new(0.70, -l - 0.07, 1.18),
            Vec3::new(0.33, 0.1, 0.09),
            0.0,
        ));
        sc.add(frame, MAT_HULL);
    }
    tow_shackle(q, sc, Vec3::new(0.62, -l - 0.12, 0.98));

    // Ferramentas e caixas de estiva sobre os para-lamas
    tool_on_deck(
        q,
        sc,
        Vec3::new(w - 0.16, -0.9, DECK_Z + 0.04),
        Vec3::new(w - 0.16, 0.7, DECK_Z + 0.04),
    );
    let box_y = if c.engine_front { -l + 0.7 } else { 0.9 };
    stow_box(
        q,
        sc,
        Vec3::new(w - 0.26, box_y, DECK_Z + 0.12),
        Vec3::new(0.20, 0.42, 0.12),
        MAT_HULL,
    );
    stow_box(
        q,
        sc,
        Vec3::new(w - 0.26, box_y - 0.95, DECK_Z + 0.10),
        Vec3::new(0.18, 0.28, 0.10),
        MAT_STOWAGE,
    );
}

/// Avalia o chassi esteirado completo.
pub fn eval_chassis(p: Vec3, sc: &mut Scene, c: &ChassisSpec) {
    let q = mirror_x(p);
    hull_body(q, sc, c);

    let t = c.track();
    track_assembly(q, sc, &t);
    if c.skirts {
        side_skirt(
            q,
            sc,
            &SkirtSpec {
                x: c.deck_w + 0.005,
                y0: t.sprocket_y + 0.15,
                y1: c.len + 0.15,
                z_bot: 0.80,
                z_top: 1.14,
                thick: 0.06,
                seg_len: 0.82,
            },
        );
    }
    deck_details(p, q, sc, c);
}
