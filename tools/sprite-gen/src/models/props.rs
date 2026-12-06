//! Props (construções militares) no estilo maquete isométrica: cada construção é uma base
//! quadrada com o conjunto típico em cima (pista e hangares, cais e guindaste, galpão e
//! contêineres, bunker e cerca, caminhão-radar e torres...). Peças em `prop_parts`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::materials::{
    MAT_ASPHALT, MAT_CONCRETE, MAT_DIRT, MAT_GRASS, MAT_GRAVEL, MAT_GRILLE, MAT_HULL, MAT_LAMP_RED,
    MAT_METAL, MAT_OLIVE_ROOF, MAT_OPTICS, MAT_PAINT, MAT_ROOF, MAT_RUBBER, MAT_STEEL, MAT_STOWAGE,
    MAT_TEAM, MAT_WATER, MAT_YELLOW,
};
use crate::models::prop_parts::{
    container, control_tower, corrugate, crate_pile, dish, fence, flag, fuel_tank, gable_hall,
    gable_hall_y, hvac, lattice_mast, local, mast_pole, parking_lines, perimeter_wall, quonset,
    sandbag_wall, slab, team_pad, tent, tile, tree, truck, v, watch_tower, wheel_set, Hall,
    TILE_HALF,
};
use crate::parts::{culled, polytope};
use crate::sdf::{box_sdf, capsule_sdf, cyl_sdf, rep, rep_lim, Axis, Scene};
use crate::vec3::Vec3;

// ---------------------------------------------------------------------------------------
// Quartel-general
// ---------------------------------------------------------------------------------------

#[allow(dead_code)]
const FLOOR_H: f32 = 0.95;

#[allow(dead_code)]
/// Prédio de escritórios de laje plana com janelas nas faces visíveis e platibanda.
fn office_block(p: Vec3, sc: &mut Scene, c: Vec3, hx: f32, hy: f32, floors: usize) {
    let h = floors as f32 * FLOOR_H;
    if culled(
        p,
        sc,
        v(c.x, c.y, h * 0.5),
        v(hx + 0.1, hy + 0.1, h * 0.5 + 0.2),
    ) {
        return;
    }
    sc.add(
        box_sdf(p, v(c.x, c.y, h * 0.5), v(hx, hy, h * 0.5), 0.03),
        MAT_CONCRETE,
    );
    let parapet = box_sdf(p, v(c.x, c.y, h + 0.07), v(hx, hy, 0.07), 0.01).max(-box_sdf(
        p,
        v(c.x, c.y, h + 0.1),
        v(hx - 0.09, hy - 0.09, 0.1),
        0.0,
    ));
    sc.add(parapet, MAT_CONCRETE);
    let wz = rep_lim(p.z - h * 0.5 - 0.06, FLOOR_H, floors);
    let wx = rep(p.x - c.x, 0.52);
    let front = box_sdf(
        v(wx, p.y - (c.y - hy), wz),
        v(0.0, 0.0, 0.0),
        v(0.15, 0.025, 0.2),
        0.01,
    )
    .max((p.x - c.x).abs() - (hx - 0.22));
    let wy = rep(p.y - c.y, 0.52);
    let side = box_sdf(
        v(p.x - (c.x - hx), wy, wz),
        v(0.0, 0.0, 0.0),
        v(0.025, 0.15, 0.2),
        0.01,
    )
    .max((p.y - c.y).abs() - (hy - 0.22));
    sc.add(front.min(side), MAT_OPTICS);
    sc.add(
        box_sdf(
            p,
            v(c.x + hx * 0.4, c.y + hy * 0.3, h + 0.16),
            v(0.22, 0.16, 0.12),
            0.02,
        ),
        MAT_METAL,
    );
    // Equipamentos de telhado: é o que se enxerga de cima.
    hvac(
        p,
        sc,
        v(c.x - hx * 0.45, c.y - hy * 0.35, h + 0.02),
        0.28,
        0.2,
        0.16,
    );
    hvac(
        p,
        sc,
        v(c.x + hx * 0.05, c.y - hy * 0.4, h + 0.02),
        0.22,
        0.22,
        0.12,
    );
}

pub fn barracks(p: Vec3, sc: &mut Scene) {
    tile(p, sc, MAT_GRASS);
    slab(p, sc, (-3.8, 3.8), (-3.8, 3.8), 0.02, MAT_CONCRETE);
    // Pátio de formatura em asfalto, estrada do portão e contorno pintado.
    slab(p, sc, (-2.3, 2.3), (-1.9, 1.9), 0.035, MAT_ASPHALT);
    slab(p, sc, (-0.5, 0.5), (-3.8, -1.9), 0.035, MAT_ASPHALT);
    let line = box_sdf(p, v(0.0, 0.0, 0.0), v(2.0, 1.6, 10.0), 0.0).abs() - 0.03;
    sc.add(line.max(p.z - 0.05).max(0.03 - p.z), MAT_PAINT);
    team_pad(p, sc, v(0.0, 0.0, 0.0), 0.7, 0.7);
    // Alojamentos baixos de telhado verde-oliva em volta do pátio.
    let mk = |cx: f32, cy: f32, hx: f32, hy: f32| Hall {
        c: v(cx, cy, 0.0),
        hx,
        hy,
        wall_h: 0.7,
        roof_h: 0.45,
        wall: MAT_CONCRETE,
        roof: MAT_OLIVE_ROOF,
    };
    gable_hall(p, sc, &mk(-1.9, 2.7, 1.6, 0.6));
    gable_hall(p, sc, &mk(1.9, 2.7, 1.6, 0.6));
    gable_hall(p, sc, &mk(-1.9, -2.7, 1.6, 0.6));
    gable_hall(p, sc, &mk(1.9, -2.7, 1.6, 0.6));
    gable_hall_y(p, sc, &mk(-3.0, 0.0, 0.95, 0.55));
    gable_hall_y(p, sc, &mk(3.0, 0.0, 0.95, 0.55));
    perimeter_wall(p, sc, v(0.0, 0.0, 0.0), 3.88, 3.88, 0.08, 0.4, (0.0, 0.55));
    truck(p, sc, v(-1.2, -1.1, 0.0), FRAC_PI_2);
    truck(p, sc, v(1.15, 1.1, 0.0), -FRAC_PI_2 + 0.1);
    flag(p, sc, v(2.0, -1.45, 0.0), 2.8);
}

// ---------------------------------------------------------------------------------------
// Fábrica
// ---------------------------------------------------------------------------------------

/// Porta de enrolar (chapa cinza com frisos horizontais) na face -y em `y`.
fn rollup_door(p: Vec3, sc: &mut Scene, x: f32, y: f32, hw: f32, h: f32) {
    let d = box_sdf(p, v(x, y - 0.015, h * 0.5), v(hw, 0.03, h * 0.5), 0.01);
    sc.add(corrugate(d, p.z, 0.09, 0.006), MAT_ROOF);
    let frame = box_sdf(
        p,
        v(x, y - 0.02, h * 0.5 + 0.04),
        v(hw + 0.07, 0.025, h * 0.5 + 0.06),
        0.0,
    )
    .max(-box_sdf(
        p,
        v(x, y, h * 0.5 - 0.1),
        v(hw, 0.2, h * 0.5 + 0.1),
        0.0,
    ));
    sc.add(frame, MAT_METAL);
}

pub fn factory(p: Vec3, sc: &mut Scene) {
    tile(p, sc, MAT_DIRT);
    slab(p, sc, (-3.9, 3.4), (-3.9, 3.4), 0.02, MAT_GRAVEL);
    for (x, y, r) in [
        (3.8, 0.5, 0.38),
        (3.8, 2.3, 0.36),
        (-3.7, 3.8, 0.38),
        (-1.5, 3.85, 0.34),
        (1.2, 3.8, 0.38),
    ] {
        tree(p, sc, v(x, y, 0.0), r);
    }
    let hall = Hall {
        c: v(-0.4, 0.7, 0.0),
        hx: 3.0,
        hy: 1.9,
        wall_h: 1.55,
        roof_h: 0.85,
        wall: MAT_CONCRETE,
        roof: MAT_OLIVE_ROOF,
    };
    gable_hall(p, sc, &hall);
    let front = hall.c.y - hall.hy;
    for x in [-2.3, -0.4, 1.5] {
        rollup_door(p, sc, x, front, 0.5, 1.15);
    }
    // Claraboias na água da frente do telhado.
    let lx = rep_lim(p.x - hall.c.x, 1.25, 4);
    let plane = hall.roof_plane(p);
    let sky = (plane - 0.1)
        .max(-plane)
        .max(lx.abs() - 0.32)
        .max((p.y - (hall.c.y - hall.hy * 0.5)).abs() - 0.28);
    sc.add(sky, MAT_OPTICS);
    for (x, h) in [(1.7, 3.9), (0.9, 3.4)] {
        sc.add(
            cyl_sdf(p, v(x, 2.0, h * 0.5), 0.22, h * 0.5, Axis::Z, 0.02),
            MAT_METAL,
        );
        sc.add(
            cyl_sdf(p, v(x, 2.0, h - 0.35), 0.235, 0.12, Axis::Z, 0.01),
            MAT_LAMP_RED,
        );
    }
    fuel_tank(p, sc, v(2.5, -2.2, 0.0), 0.36, 0.85, true, MAT_ROOF);
    fuel_tank(p, sc, v(2.5, -3.2, 0.0), 0.36, 0.85, true, MAT_ROOF);
    crate_pile(p, sc, v(-2.8, -2.9, 0.0), 3, 2);
    crate_pile(p, sc, v(-0.3, -2.7, 0.0), 2, 2);
    // Friso da equipe na cumeeira (visível de cima) e caminhões nas vagas do pátio.
    sc.add(
        box_sdf(
            p,
            v(hall.c.x, hall.c.y, hall.wall_h + hall.roof_h),
            v(hall.hx - 0.3, 0.12, 0.05),
            0.01,
        ),
        MAT_TEAM,
    );
    parking_lines(p, sc, 0.1, 1.8, -2.6, 0.95, 2);
    truck(p, sc, v(0.525, -2.6, 0.0), 0.05);
    truck(p, sc, v(1.375, -2.55, 0.0), -0.04);
}

// ---------------------------------------------------------------------------------------
// Base aérea
// ---------------------------------------------------------------------------------------

/// Caça a jato estacionado (fuselagem, asa delta, empenagem, cockpit e insígnias da equipe).
fn jet(p: Vec3, sc: &mut Scene, c: Vec3, yaw: f32) {
    if culled(p, sc, v(c.x, c.y, 0.45), v(1.4, 1.4, 0.5)) {
        return;
    }
    let l = local(p, c, yaw);
    let z0 = 0.34;
    let body = capsule_sdf(l, v(0.0, -1.0, z0), v(0.0, 0.85, z0), 0.15).min(capsule_sdf(
        l,
        v(0.0, 0.85, z0),
        v(0.0, 1.3, z0 - 0.02),
        0.06,
    ));
    sc.add(body, MAT_ROOF);
    sc.add(
        capsule_sdf(l, v(0.0, 0.4, z0 + 0.12), v(0.0, 0.75, z0 + 0.1), 0.075),
        MAT_OPTICS,
    );
    let ax = l.x.abs();
    let wing = ((l.z - z0).abs() - 0.025)
        .max((l.y - (0.3 - 0.8 * ax)) * 0.78)
        .max(-0.55 - l.y)
        .max(ax - 0.95);
    let tail = ((l.z - z0).abs() - 0.02)
        .max((l.y - (-0.62 - 0.5 * ax)) * 0.9)
        .max(-1.02 - l.y)
        .max(ax - 0.42);
    sc.add(wing.min(tail), MAT_ROOF);
    let fin = (l.x.abs() - 0.022)
        .max(l.z - (z0 + 0.6))
        .max(z0 - l.z)
        .max((l.y - (-0.5 - 0.7 * (l.z - z0))) * 0.8)
        .max(-1.02 - l.y);
    sc.add(fin, MAT_ROOF);
    let roundel = cyl_sdf(
        v(ax, l.y, l.z),
        v(0.55, -0.25, z0 + 0.025),
        0.12,
        0.012,
        Axis::Z,
        0.0,
    );
    sc.add(roundel, MAT_TEAM);
    let q = v(ax, l.y, l.z);
    sc.add(
        capsule_sdf(q, v(0.3, -0.25, 0.0), v(0.3, -0.25, z0), 0.03).min(capsule_sdf(
            l,
            v(0.0, 0.8, 0.0),
            v(0.0, 0.8, z0),
            0.03,
        )),
        MAT_RUBBER,
    );
}

pub fn airbase(p: Vec3, sc: &mut Scene) {
    tile(p, sc, MAT_GRASS);
    slab(p, sc, (-2.1, 3.4), (-3.9, 3.9), 0.02, MAT_CONCRETE);
    for (x, y, r) in [(3.8, 0.2, 0.36), (3.8, 1.9, 0.38), (3.75, 3.5, 0.34)] {
        tree(p, sc, v(x, y, 0.0), r);
    }
    slab(
        p,
        sc,
        (-TILE_HALF, -2.1),
        (-TILE_HALF, TILE_HALF),
        0.03,
        MAT_ASPHALT,
    );
    let dash_y = rep_lim(p.y, 1.05, 8);
    let marks = box_sdf(
        v(p.x, dash_y, p.z),
        v(-3.15, 0.0, 0.035),
        v(0.06, 0.3, 0.01),
        0.0,
    )
    .min(box_sdf(
        v((p.x + 3.15).abs(), p.y, p.z),
        v(0.85, 0.0, 0.035),
        v(0.035, 4.05, 0.01),
        0.0,
    ));
    sc.add(marks, MAT_PAINT);
    let taxi = box_sdf(p, v(-0.3, -0.5, 0.012), v(0.04, 3.0, 0.012), 0.0).min(box_sdf(
        p,
        v(-1.2, -3.45, 0.012),
        v(0.9, 0.04, 0.012),
        0.0,
    ));
    sc.add(taxi, MAT_YELLOW);
    quonset(p, sc, v(1.6, 1.3, 0.0), 1.45, 1.75, MAT_ROOF);
    quonset(p, sc, v(-1.0, 3.1, 0.0), 0.72, 0.75, MAT_HULL);
    control_tower(p, sc, v(3.1, -2.7, 0.0), 2.3);
    jet(p, sc, v(-1.0, -1.2, 0.0), 0.55);
    sc.add(
        box_sdf(p, v(0.3, 3.3, 0.3), v(0.35, 0.3, 0.3), 0.03),
        MAT_CONCRETE,
    );
    mast_pole(p, sc, v(0.45, 3.45, 0.6), 0.9);
}

// ---------------------------------------------------------------------------------------
// Porto naval
// ---------------------------------------------------------------------------------------

const PIER_X: (f32, f32) = (-4.0, -0.2);
const DECK_TOP: f32 = 0.52;

/// Cais de concreto sobre pilares, com trilhos do guindaste, defensas e cabeços.
fn pier(p: Vec3, sc: &mut Scene) {
    let cx = (PIER_X.0 + PIER_X.1) * 0.5;
    let hx = (PIER_X.1 - PIER_X.0) * 0.5;
    sc.add(
        box_sdf(p, v(cx, 0.0, DECK_TOP - 0.12), v(hx, 4.0, 0.12), 0.02),
        MAT_CONCRETE,
    );
    let py = rep_lim(p.y, 1.3, 7);
    let px = rep_lim(p.x - cx, hx * 2.0 - 0.4, 2);
    sc.add(
        cyl_sdf(
            v(px, py, p.z),
            v(0.0, 0.0, 0.0),
            0.13,
            DECK_TOP - 0.1,
            Axis::Z,
            0.02,
        ),
        MAT_CONCRETE,
    );
    let rails = box_sdf(
        v((p.x + 2.15).abs(), p.y, p.z),
        v(1.35, 0.0, DECK_TOP + 0.01),
        v(0.03, 3.95, 0.015),
        0.0,
    );
    sc.add(rails, MAT_STEEL);
    let fy = rep_lim(p.y, 0.9, 9);
    sc.add(
        box_sdf(
            v(p.x, fy, p.z),
            v(PIER_X.1 + 0.02, 0.0, DECK_TOP - 0.2),
            v(0.05, 0.14, 0.18),
            0.03,
        ),
        MAT_RUBBER,
    );
    let by = rep_lim(p.y, 1.8, 5);
    sc.add(
        cyl_sdf(
            v(p.x, by, p.z),
            v(PIER_X.1 - 0.2, 0.0, DECK_TOP + 0.09),
            0.07,
            0.09,
            Axis::Z,
            0.03,
        ),
        MAT_METAL,
    );
}

/// Guindaste pórtico amarelo sobre o cais, com lança que avança sobre o navio.
fn gantry_crane(p: Vec3, sc: &mut Scene) {
    let (x0, x1, y0, y1) = (-3.5, -0.8, 0.7, 2.2);
    let top = 3.3;
    let ym = (y0 + y1) * 0.5;
    let half_h = (top - DECK_TOP) * 0.5;
    if culled(
        p,
        sc,
        v(-0.5, ym, DECK_TOP + half_h + 0.3),
        v(3.7, 1.0, half_h + 0.6),
    ) {
        return;
    }
    let lx = rep_lim(p.x - (x0 + x1) * 0.5, x1 - x0, 2);
    let ly = rep_lim(p.y - ym, y1 - y0, 2);
    let legs = box_sdf(
        v(lx, ly, p.z),
        v(0.0, 0.0, DECK_TOP + half_h),
        v(0.1, 0.1, half_h),
        0.02,
    );
    let sills = box_sdf(
        v(lx, p.y - ym, p.z),
        v(0.0, 0.0, DECK_TOP + 0.12),
        v(0.13, (y1 - y0) * 0.5 + 0.2, 0.1),
        0.02,
    );
    let portal = box_sdf(
        v(lx, p.y - ym, p.z),
        v(0.0, 0.0, top - 0.25),
        v(0.09, (y1 - y0) * 0.5, 0.1),
        0.02,
    );
    let brace = capsule_sdf(
        v(lx, p.y, p.z),
        v(0.0, y0, DECK_TOP + 0.3),
        v(0.0, y1, top - 0.45),
        0.05,
    );
    sc.add(legs.min(sills).min(portal).min(brace), MAT_YELLOW);
    let boom = box_sdf(p, v(-0.5, ym, top), v(3.4, 0.2, 0.13), 0.02);
    let holes = box_sdf(
        v(rep(p.x, 0.42), p.y, p.z),
        v(0.0, ym, top),
        v(0.13, 0.3, 0.07),
        0.0,
    );
    sc.add(boom.max(-holes), MAT_YELLOW);
    sc.add(
        box_sdf(p, v(-3.35, ym, top + 0.42), v(0.45, 0.38, 0.3), 0.03),
        MAT_CONCRETE,
    );
    let tx = 1.5;
    sc.add(
        box_sdf(p, v(tx, ym, top - 0.1), v(0.24, 0.26, 0.14), 0.02),
        MAT_METAL,
    );
    let cable = capsule_sdf(
        v((p.x - tx).abs(), p.y, p.z),
        v(0.12, ym, 1.95),
        v(0.12, ym, top - 0.2),
        0.014,
    );
    sc.add(cable, MAT_STEEL);
    container(p, sc, v(tx, ym, 1.4), true, MAT_TEAM);
}

/// Navio de guerra atracado: casco afilado na proa, faixa da equipe na linha d'água,
/// superestrutura, chaminé, mastro com radar e canhão de proa.
fn warship(p: Vec3, sc: &mut Scene, c: Vec3) {
    if culled(p, sc, c + v(0.0, 0.1, 1.2), v(0.95, 3.6, 1.7)) {
        return;
    }
    let l = p - c;
    let beam = 0.72 - (l.y - 1.2).max(0.0) * 0.32;
    let hull = ((l.x.abs() - beam) * 0.95)
        .max(l.y - 3.45)
        .max(-3.2 - l.y)
        .max(l.z - 0.62)
        .max(-0.2 - l.z);
    sc.add(hull, MAT_ROOF);
    sc.add((hull - 0.015).max((l.z - 0.08).abs() - 0.07), MAT_TEAM);
    let deck = ((l.x.abs() - beam + 0.05) * 0.95)
        .max(l.y - 3.35)
        .max(-3.1 - l.y)
        .max((l.z - 0.635).abs() - 0.02);
    sc.add(deck, MAT_METAL);
    sc.add(
        box_sdf(l, v(0.0, -0.5, 0.95), v(0.5, 1.0, 0.34), 0.04),
        MAT_ROOF,
    );
    sc.add(
        box_sdf(l, v(0.0, 0.25, 1.45), v(0.42, 0.38, 0.22), 0.04),
        MAT_ROOF,
    );
    sc.add(
        box_sdf(l, v(0.0, 0.62, 1.5), v(0.36, 0.025, 0.06), 0.01),
        MAT_OPTICS,
    );
    sc.add(
        box_sdf(l, v(0.0, -1.15, 1.55), v(0.2, 0.3, 0.3), 0.06),
        MAT_METAL,
    );
    sc.add(
        capsule_sdf(l, v(0.0, 0.0, 1.6), v(0.0, 0.0, 2.65), 0.04),
        MAT_STEEL,
    );
    sc.add(
        capsule_sdf(l, v(-0.35, 0.0, 2.3), v(0.35, 0.0, 2.3), 0.022),
        MAT_STEEL,
    );
    sc.add((l - v(0.0, 0.0, 2.72)).len() - 0.13, MAT_PAINT);
    sc.add(
        cyl_sdf(l, v(0.0, 1.85, 0.75), 0.24, 0.1, Axis::Z, 0.04),
        MAT_ROOF,
    );
    sc.add(
        capsule_sdf(l, v(0.0, 1.95, 0.8), v(0.0, 2.6, 0.84), 0.035),
        MAT_METAL,
    );
    let heli = cyl_sdf(l, v(0.0, -2.55, 0.66), 0.42, 0.006, Axis::Z, 0.0);
    sc.add(heli.abs() - 0.012, MAT_PAINT);
}

pub fn port(p: Vec3, sc: &mut Scene) {
    tile(p, sc, MAT_WATER);
    pier(p, sc);
    gantry_crane(p, sc);
    warship(p, sc, v(1.85, -0.1, 0.0));
    container(p, sc, v(-3.3, -2.9, DECK_TOP), false, MAT_HULL);
    container(p, sc, v(-2.7, -2.9, DECK_TOP), false, MAT_STOWAGE);
    container(p, sc, v(-3.0, -2.9, DECK_TOP + 0.54), false, MAT_TEAM);
    for b in [v(3.5, -3.5, 0.0), v(0.5, -3.7, 0.0), v(3.6, 3.2, 0.0)] {
        sc.add((p - (b + v(0.0, 0.0, 0.05))).len() - 0.12, MAT_LAMP_RED);
    }
}

// ---------------------------------------------------------------------------------------
// Depósito de suprimentos
// ---------------------------------------------------------------------------------------

pub fn depot(p: Vec3, sc: &mut Scene) {
    tile(p, sc, MAT_DIRT);
    slab(p, sc, (-3.4, 3.9), (-3.9, 3.4), 0.02, MAT_GRAVEL);
    for (x, y, r) in [
        (-3.8, 1.4, 0.38),
        (-3.8, 3.0, 0.36),
        (-3.8, -2.4, 0.40),
        (-1.0, 3.85, 0.34),
        (0.6, 3.85, 0.34),
    ] {
        tree(p, sc, v(x, y, 0.0), r);
    }
    let hall = Hall {
        c: v(-1.0, 1.7, 0.0),
        hx: 2.2,
        hy: 1.5,
        wall_h: 1.3,
        roof_h: 0.7,
        wall: MAT_CONCRETE,
        roof: MAT_ROOF,
    };
    gable_hall(p, sc, &hall);
    sc.add(
        box_sdf(
            p,
            v(-1.0, hall.c.y - hall.hy - 0.01, 0.55),
            v(0.75, 0.03, 0.55),
            0.01,
        ),
        MAT_GRILLE,
    );
    sc.add(
        box_sdf(
            p,
            v(hall.c.x - hall.hx - 0.01, 1.7, 0.5),
            v(0.03, 0.5, 0.5),
            0.01,
        ),
        MAT_GRILLE,
    );
    for (x, mat) in [
        (1.95, MAT_HULL),
        (2.55, MAT_STOWAGE),
        (3.15, MAT_HULL),
        (3.75, MAT_HULL),
    ] {
        container(p, sc, v(x, 2.6, 0.0), false, mat);
    }
    container(p, sc, v(2.25, 2.6, 0.54), false, MAT_HULL);
    container(p, sc, v(2.85, 2.6, 0.54), false, MAT_TEAM);
    container(p, sc, v(3.0, 0.7, 0.0), true, MAT_STOWAGE);
    container(p, sc, v(3.0, 0.15, 0.0), true, MAT_HULL);
    fuel_tank(p, sc, v(-3.1, -0.9, 0.0), 0.36, 0.75, false, MAT_ROOF);
    fuel_tank(p, sc, v(-2.25, -0.9, 0.0), 0.36, 0.75, false, MAT_ROOF);
    crate_pile(p, sc, v(-0.6, -3.0, 0.0), 3, 2);
    crate_pile(p, sc, v(0.4, -1.0, 0.0), 2, 1);
    truck(p, sc, v(1.7, -2.6, 0.0), PI + 0.35);
    truck(p, sc, v(3.2, -2.3, 0.0), PI);
    sc.add(
        box_sdf(
            p,
            v(hall.c.x, hall.c.y, hall.wall_h + hall.roof_h),
            v(hall.hx - 0.3, 0.12, 0.05),
            0.01,
        ),
        MAT_TEAM,
    );
}

// ---------------------------------------------------------------------------------------
// Fortificação
// ---------------------------------------------------------------------------------------

/// Casamata octogonal de concreto com topo chanfrado, seteiras, porta e duas cúpulas.
fn bunker(p: Vec3, sc: &mut Scene, c: Vec3) {
    let r = 1.45;
    let top = 1.15;
    if culled(
        p,
        sc,
        v(c.x, c.y, top * 0.5 + 0.1),
        v(r + 0.1, r + 0.1, top * 0.5 + 0.3),
    ) {
        return;
    }
    let mut planes = [(v(0.0, 0.0, 1.0), v(c.x, c.y, top)); 17];
    for k in 0..8 {
        let a = k as f32 * TAU / 8.0;
        let n = v(a.cos(), a.sin(), 0.0);
        planes[1 + k] = (n, c + n * r);
        planes[9 + k] = (
            v(a.cos(), a.sin(), 1.1),
            c + n * (r - 0.45) + v(0.0, 0.0, top),
        );
    }
    let mut body = polytope(p, &planes, 0.04).max(-p.z);
    let rel = p - c;
    let rxy = (rel.x * rel.x + rel.y * rel.y).sqrt();
    let ang = rep(rel.y.atan2(rel.x) - TAU / 16.0, TAU / 8.0);
    let slit = (ang.abs() * rxy - 0.26)
        .max((p.z - 0.72).abs() - 0.065)
        .max(r - 0.35 - rxy);
    let door = box_sdf(p, v(c.x, c.y - r, 0.42), v(0.34, 0.35, 0.42), 0.02);
    body = body.max(-slit).max(-door);
    sc.add(body, MAT_CONCRETE);
    sc.add(
        box_sdf(p, v(c.x, c.y - r + 0.26, 0.42), v(0.3, 0.03, 0.4), 0.01),
        MAT_GRILLE,
    );
    let cq = v((p.x - c.x).abs(), p.y - c.y, p.z);
    sc.add(
        box_sdf(cq, v(0.45, 0.05, top + 0.12), v(0.24, 0.24, 0.13), 0.04),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(cq, v(0.45, -0.2, top + 0.14), v(0.14, 0.03, 0.035), 0.0),
        MAT_GRILLE,
    );
}

pub fn fortification(p: Vec3, sc: &mut Scene) {
    tile(p, sc, MAT_DIRT);
    for (x, y, r) in [(-3.3, 3.2, 0.34), (3.3, -3.3, 0.32), (3.3, -0.4, 0.30)] {
        tree(p, sc, v(x, y, 0.0), r);
    }
    bunker(p, sc, v(0.0, 0.5, 0.0));
    sandbag_wall(p, sc, true, (-2.2, -0.5), -1.55, 3);
    sandbag_wall(p, sc, true, (0.5, 2.2), -1.55, 3);
    sandbag_wall(p, sc, false, (-1.3, 2.3), -2.35, 2);
    sandbag_wall(p, sc, false, (-1.3, 2.3), 2.35, 2);
    fence(p, sc, v(0.0, 0.0, 0.0), 3.85, 3.85, 1.0);
    watch_tower(p, sc, v(2.95, 2.95, 0.0), 1.9);
    team_pad(p, sc, v(-2.9, -2.9, 0.0), 0.45, 0.45);
    crate_pile(p, sc, v(-3.0, 0.9, 0.0), 2, 2);
    flag(p, sc, v(0.75, 1.15, 1.02), 1.35);
}

// ---------------------------------------------------------------------------------------
// Estação de radar
// ---------------------------------------------------------------------------------------

/// Caminhão-radar 6x6: cabine, abrigo com painel da equipe, sapatas e antena inclinada.
fn radar_truck(p: Vec3, sc: &mut Scene, c: Vec3, yaw: f32) {
    if culled(p, sc, v(c.x, c.y, 1.1), v(1.6, 1.6, 1.3)) {
        return;
    }
    let l = local(p, c, yaw);
    sc.add(
        box_sdf(l, v(0.0, 0.0, 0.42), v(0.42, 1.35, 0.08), 0.02),
        MAT_METAL,
    );
    sc.add(
        box_sdf(l, v(0.0, 1.05, 0.78), v(0.45, 0.32, 0.34), 0.06),
        MAT_HULL,
    );
    sc.add(
        box_sdf(l, v(0.0, 1.38, 0.88), v(0.38, 0.02, 0.13), 0.01),
        MAT_OPTICS,
    );
    sc.add(
        box_sdf(l, v(0.0, -0.3, 0.92), v(0.5, 0.95, 0.42), 0.05),
        MAT_HULL,
    );
    sc.add(
        box_sdf(l, v(-0.52, -0.3, 0.95), v(0.02, 0.6, 0.22), 0.01),
        MAT_TEAM,
    );
    sc.add(
        box_sdf(l, v(0.52, -0.3, 0.95), v(0.02, 0.6, 0.22), 0.01),
        MAT_TEAM,
    );
    wheel_set(l, sc, &[0.95, -0.45, -1.0], 0.4, 0.22);
    let q = v(l.x.abs(), l.y, l.z);
    sc.add(
        capsule_sdf(q, v(0.5, -1.05, 0.5), v(0.75, -1.05, 0.04), 0.04).min(capsule_sdf(
            q,
            v(0.5, 0.45, 0.5),
            v(0.75, 0.45, 0.04),
            0.04,
        )),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(l, v(0.0, -0.5, 1.45), 0.08, 0.12, Axis::Z, 0.02),
        MAT_METAL,
    );
    // Painel de antena inclinado 30° sobre o abrigo.
    let (s, co) = (0.5f32, 0.866f32);
    let (ry, rz) = (l.y + 0.5, l.z - 1.95);
    let panel = box_sdf(
        v(l.x, ry * co - rz * s, ry * s + rz * co),
        v(0.0, 0.0, 0.0),
        v(0.75, 0.05, 0.42),
        0.03,
    );
    sc.add(corrugate(panel, l.x, 0.12, 0.008), MAT_HULL);
}

/// Antena Yagi: mastro com travessas horizontais e estais.
fn yagi(p: Vec3, sc: &mut Scene, base: Vec3, h: f32) {
    if culled(
        p,
        sc,
        base + v(0.0, 0.0, h * 0.5 + 0.2),
        v(0.65, 0.65, h * 0.5 + 0.3),
    ) {
        return;
    }
    sc.add(capsule_sdf(p, base, base + v(0.0, 0.0, h), 0.03), MAT_STEEL);
    let ly = rep_lim(p.y - base.y, 0.16, 6);
    let bars = box_sdf(
        v(p.x, ly, p.z),
        v(base.x, 0.0, base.z + h - 0.15),
        v(0.32, 0.012, 0.012),
        0.0,
    )
    .min(box_sdf(
        p,
        v(base.x, base.y, base.z + h - 0.15),
        v(0.015, 0.5, 0.015),
        0.0,
    ));
    sc.add(bars, MAT_STEEL);
    let q = v((p.x - base.x).abs(), (p.y - base.y).abs(), p.z - base.z);
    sc.add(
        capsule_sdf(q, v(0.0, 0.0, h * 0.7), v(0.55, 0.55, 0.0), 0.012),
        MAT_STEEL,
    );
}

pub fn radar(p: Vec3, sc: &mut Scene) {
    tile(p, sc, MAT_DIRT);
    for (x, y, r) in [(3.2, -3.2, 0.34), (-3.3, 0.6, 0.34), (0.2, 2.3, 0.34)] {
        tree(p, sc, v(x, y, 0.0), r);
    }
    slab(p, sc, (-3.2, 2.7), (-2.8, 1.7), 0.05, MAT_CONCRETE);
    fence(p, sc, v(0.0, 0.0, 0.0), 3.85, 3.85, 1.0);
    team_pad(p, sc, v(0.9, -2.3, 0.0), 0.5, 0.4);
    radar_truck(p, sc, v(-0.5, -0.6, 0.05), FRAC_PI_2 + 0.25);
    lattice_mast(p, sc, v(-3.0, 2.9, 0.0), 3.1, 0.24);
    lattice_mast(p, sc, v(-1.8, 3.3, 0.0), 2.5, 0.2);
    yagi(p, sc, v(2.6, 3.0, 0.0), 2.2);
    tent(p, sc, v(2.3, 0.4, 0.05), 0.85, 1.1, 0.95);
    dish(p, sc, v(2.9, -1.5, 0.75), 0.42, v(-0.45, -0.7, 0.55), 0.7);
    crate_pile(p, sc, v(-3.0, -1.6, 0.05), 2, 2);
    sandbag_wall(p, sc, true, (0.3, 2.3), -3.3, 2);
    sc.add(
        box_sdf(p, v(-1.6, -3.1, 0.2), v(0.3, 0.2, 0.15), 0.03),
        MAT_STOWAGE,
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
