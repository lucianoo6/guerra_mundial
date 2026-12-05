//! Props (construções militares): port exato de `models.py`.

use crate::materials::{
    MAT_CONCRETE, MAT_HULL, MAT_METAL, MAT_OPTICS, MAT_ROOF, MAT_STOWAGE, MAT_TEAM, MAT_TRACK,
};
use crate::sdf::{box_sdf, cyl_sdf, sphere_sdf, Axis, Scene};
use crate::vec3::Vec3;

#[inline]
fn pad(p: Vec3, sc: &mut Scene, hx: f32, hy: f32) {
    sc.add(
        box_sdf(p, Vec3::new(0.0, 0.0, 0.06), Vec3::new(hx, hy, 0.06), 0.02),
        MAT_CONCRETE,
    );
}

pub fn barracks(p: Vec3, sc: &mut Scene) {
    pad(p, sc, 3.6, 3.4);
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, 0.0, 0.95),
            Vec3::new(1.7, 2.9, 0.85),
            0.05,
        ),
        MAT_CONCRETE,
    );
    let roof = box_sdf(
        p,
        Vec3::new(0.0, 0.0, 2.05),
        Vec3::new(1.95, 3.15, 0.65),
        0.04,
    )
    .max(p.x.abs() * 0.75 + p.z - 3.05);
    sc.add(roof, MAT_ROOF);
    for i in 0..4 {
        for s in [-1.0f32, 1.0] {
            sc.add(
                box_sdf(
                    p,
                    Vec3::new(s * 1.71, -2.0 + i as f32 * 1.3, 1.2),
                    Vec3::new(0.03, 0.30, 0.28),
                    0.01,
                ),
                MAT_OPTICS,
            );
        }
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, -2.92, 0.75),
            Vec3::new(0.45, 0.03, 0.62),
            0.01,
        ),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(p, Vec3::new(2.8, -2.6, 2.2), 0.04, 2.1, Axis::Z, 0.0),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(3.05, -2.6, 3.9),
            Vec3::new(0.28, 0.02, 0.18),
            0.01,
        ),
        MAT_TEAM,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-2.6, 2.7, 0.35),
            Vec3::new(0.9, 0.25, 0.28),
            0.1,
        ),
        MAT_STOWAGE,
    );
}

pub fn factory(p: Vec3, sc: &mut Scene) {
    pad(p, sc, 4.6, 3.6);
    sc.add(
        box_sdf(
            p,
            Vec3::new(-0.6, 0.0, 1.15),
            Vec3::new(3.3, 2.7, 1.05),
            0.05,
        ),
        MAT_CONCRETE,
    );
    for i in 0..3 {
        let y = -1.8 + i as f32 * 1.8;
        let saw = box_sdf(p, Vec3::new(-0.6, y, 2.55), Vec3::new(3.4, 0.9, 0.55), 0.03)
            .max((p.y - y) * 0.9 - p.z + 2.0);
        sc.add(saw, MAT_ROOF);
        sc.add(
            box_sdf(
                p,
                Vec3::new(-0.6, y + 0.72, 2.45),
                Vec3::new(3.0, 0.03, 0.38),
                0.01,
            ),
            MAT_OPTICS,
        );
    }
    for x in [-3.0f32, -2.4] {
        sc.add(
            cyl_sdf(p, Vec3::new(x, 2.2, 3.6), 0.28, 1.5, Axis::Z, 0.03),
            MAT_METAL,
        );
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(3.1, -0.5, 0.75),
            Vec3::new(0.9, 1.6, 0.65),
            0.04,
        ),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(3.1, -0.5, 1.15),
            Vec3::new(0.96, 1.66, 0.16),
            0.02,
        ),
        MAT_TEAM,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-2.2, -2.72, 0.7),
            Vec3::new(1.1, 0.03, 0.55),
            0.01,
        ),
        MAT_METAL,
    );
}

pub fn airbase(p: Vec3, sc: &mut Scene) {
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, 0.0, 0.04),
            Vec3::new(3.0, 7.0, 0.04),
            0.01,
        ),
        MAT_TRACK,
    );
    for i in 0..7 {
        sc.add(
            box_sdf(
                p,
                Vec3::new(0.0, -5.4 + i as f32 * 1.8, 0.09),
                Vec3::new(0.1, 0.5, 0.01),
                0.0,
            ),
            MAT_CONCRETE,
        );
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(3.8, 3.5, 0.04),
            Vec3::new(1.8, 2.5, 0.04),
            0.01,
        ),
        MAT_TRACK,
    );
    let h = cyl_sdf(p, Vec3::new(3.8, 3.5, 0.0), 1.9, 2.4, Axis::Y, 0.05);
    sc.add(h.max(-p.z), MAT_CONCRETE);
    sc.add(
        box_sdf(p, Vec3::new(3.8, 1.1, 0.8), Vec3::new(1.5, 0.04, 0.8), 0.01),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-3.7, -3.0, 1.2),
            Vec3::new(0.55, 0.55, 1.15),
            0.04,
        ),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-3.7, -3.0, 2.55),
            Vec3::new(0.85, 0.85, 0.28),
            0.04,
        ),
        MAT_OPTICS,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-3.7, -3.0, 2.95),
            Vec3::new(0.95, 0.95, 0.06),
            0.02,
        ),
        MAT_ROOF,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(3.8, 1.06, 1.55),
            Vec3::new(1.1, 0.06, 0.18),
            0.02,
        ),
        MAT_TEAM,
    );
}

pub fn port(p: Vec3, sc: &mut Scene) {
    sc.add(
        box_sdf(p, Vec3::new(0.0, 0.0, 0.2), Vec3::new(4.2, 3.2, 0.2), 0.03),
        MAT_CONCRETE,
    );
    for s in [-1.0f32, 1.0] {
        sc.add(
            box_sdf(
                p,
                Vec3::new(s * 1.6, 0.0, 1.5),
                Vec3::new(0.12, 0.12, 1.3),
                0.02,
            ),
            MAT_TEAM,
        );
        sc.add(
            box_sdf(
                p,
                Vec3::new(s * 1.6, 1.6, 1.5),
                Vec3::new(0.12, 0.12, 1.3),
                0.02,
            ),
            MAT_TEAM,
        );
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, 0.8, 2.95),
            Vec3::new(1.9, 1.1, 0.14),
            0.03,
        ),
        MAT_TEAM,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, 3.2, 3.0),
            Vec3::new(0.14, 2.6, 0.10),
            0.02,
        ),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, 0.8, 2.35),
            Vec3::new(0.30, 0.28, 0.22),
            0.04,
        ),
        MAT_METAL,
    );
    let cols = [MAT_TEAM, MAT_STOWAGE, MAT_ROOF, MAT_METAL];
    for i in 0..4usize {
        for j in 0..2usize {
            sc.add(
                box_sdf(
                    p,
                    Vec3::new(-3.3 + i as f32 * 1.0, -2.0 + j as f32 * 0.7, 0.75),
                    Vec3::new(0.45, 0.30, 0.30),
                    0.02,
                ),
                cols[(i + j) % 4],
            );
        }
    }
    for i in 0..3usize {
        sc.add(
            box_sdf(
                p,
                Vec3::new(-3.3 + i as f32 * 1.0, -2.0, 1.35),
                Vec3::new(0.45, 0.30, 0.30),
                0.02,
            ),
            cols[(i + 1) % 4],
        );
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(3.2, -1.8, 0.75),
            Vec3::new(0.7, 0.9, 0.5),
            0.04,
        ),
        MAT_CONCRETE,
    );
}

pub fn depot(p: Vec3, sc: &mut Scene) {
    pad(p, sc, 3.8, 3.3);
    let bldg = box_sdf(
        p,
        Vec3::new(-1.0, -0.6, 1.1),
        Vec3::new(2.2, 1.7, 1.0),
        0.04,
    )
    .max((p.y + 0.6).abs() * 0.5 + p.z - 2.55);
    sc.add(bldg, MAT_CONCRETE);
    sc.add(
        box_sdf(
            p,
            Vec3::new(-1.0, -2.32, 0.8),
            Vec3::new(1.2, 0.03, 0.7),
            0.01,
        ),
        MAT_METAL,
    );
    for i in 0..3 {
        let mat = if i != 1 { MAT_STOWAGE } else { MAT_HULL };
        sc.add(
            cyl_sdf(
                p,
                Vec3::new(2.6, -2.2 + i as f32 * 1.6, 0.9),
                0.62,
                0.8,
                Axis::Z,
                0.05,
            ),
            mat,
        );
    }
    for i in 0..3 {
        for j in 0..2 {
            sc.add(
                box_sdf(
                    p,
                    Vec3::new(-2.5 + i as f32 * 0.9, 2.4 - j as f32 * 0.7, 0.4),
                    Vec3::new(0.38, 0.30, 0.35),
                    0.03,
                ),
                MAT_STOWAGE,
            );
        }
    }
    sc.add(
        box_sdf(
            p,
            Vec3::new(-2.5, 2.4, 1.1),
            Vec3::new(0.38, 0.30, 0.30),
            0.03,
        ),
        MAT_STOWAGE,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.5, 2.5, 0.5),
            Vec3::new(0.35, 0.28, 0.3),
            0.03,
        ),
        MAT_TEAM,
    );
}

pub fn fortification(p: Vec3, sc: &mut Scene) {
    pad(p, sc, 3.4, 3.1);
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, 0.0, 0.95),
            Vec3::new(1.9, 1.5, 0.85),
            0.22,
        ),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, -1.5, 1.2),
            Vec3::new(1.1, 0.04, 0.12),
            0.0,
        ),
        MAT_OPTICS,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(-1.9, 0.0, 1.2),
            Vec3::new(0.04, 0.8, 0.12),
            0.0,
        ),
        MAT_OPTICS,
    );
    for i in 0..7 {
        sc.add(
            box_sdf(
                p,
                Vec3::new(-2.6 + i as f32 * 0.86, -2.5, 0.38),
                Vec3::new(0.4, 0.26, 0.26),
                0.12,
            ),
            MAT_STOWAGE,
        );
    }
    for i in 0..3 {
        sc.add(
            box_sdf(
                p,
                Vec3::new(-2.2 + i as f32 * 0.86, -2.5, 0.88),
                Vec3::new(0.4, 0.26, 0.24),
                0.12,
            ),
            MAT_STOWAGE,
        );
    }
    sc.add(
        cyl_sdf(p, Vec3::new(0.8, 0.2, 1.95), 0.55, 0.14, Axis::Z, 0.04),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(p, Vec3::new(0.8, 1.2, 2.0), 0.06, 0.8, Axis::Y, 0.01),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(2.8, 0.0, 0.8),
            Vec3::new(0.04, 1.9, 0.35),
            0.01,
        ),
        MAT_METAL,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.0, 1.4, 1.82),
            Vec3::new(0.55, 0.03, 0.10),
            0.0,
        ),
        MAT_TEAM,
    );
}

pub fn radar(p: Vec3, sc: &mut Scene) {
    pad(p, sc, 3.0, 3.0);
    sc.add(
        box_sdf(
            p,
            Vec3::new(-1.4, -1.4, 0.7),
            Vec3::new(1.2, 1.0, 0.6),
            0.05,
        ),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(
            p,
            Vec3::new(0.6, 0.4, 2.0),
            Vec3::new(0.28, 0.28, 2.0),
            0.03,
        ),
        MAT_METAL,
    );
    sc.add(
        box_sdf(p, Vec3::new(0.6, 0.4, 2.0), Vec3::new(0.7, 0.04, 0.04), 0.0),
        MAT_METAL,
    );
    let dish = sphere_sdf(p, Vec3::new(0.6, 0.4, 4.35), 1.05).max(-(p.y - 0.4) - 0.2);
    sc.add(dish, MAT_CONCRETE);
    sc.add(sphere_sdf(p, Vec3::new(0.6, 0.55, 4.35), 0.2), MAT_TEAM);
    sc.add(
        box_sdf(
            p,
            Vec3::new(-1.4, -2.42, 0.72),
            Vec3::new(0.85, 0.05, 0.16),
            0.02,
        ),
        MAT_TEAM,
    );
    sc.add(
        cyl_sdf(p, Vec3::new(0.6, 1.0, 4.35), 0.04, 0.5, Axis::Y, 0.0),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(p, Vec3::new(-2.4, 1.8, 1.6), 0.03, 1.5, Axis::Z, 0.0),
        MAT_METAL,
    );
}

pub type PropFn = fn(Vec3, &mut Scene);

pub const PROPS: [(&str, PropFn); 7] = [
    ("barracks", barracks),
    ("factory", factory),
    ("airbase", airbase),
    ("port", port),
    ("depot", depot),
    ("fortification", fortification),
    ("radar", radar),
];
