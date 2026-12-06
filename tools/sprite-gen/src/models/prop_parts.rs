//! Peças das construções (props) no estilo maquete isométrica: base em bloco, hangar em arco,
//! torre de controle, galpão de chapa, contêiner, tanque, caminhão, sacos de areia, cerca...
//!
//! Convenção: x = direita, y = fundo, z = cima, topo da base em z = 0. A câmera dos props vê
//! as faces -x e -y; peças altas ficam ao fundo (+x, +y) para não esconder o resto.

use std::f32::consts::TAU;

use crate::materials::{
    MAT_CONCRETE, MAT_GRILLE, MAT_HULL, MAT_LAMP, MAT_LAMP_RED, MAT_METAL, MAT_OPTICS, MAT_PAINT,
    MAT_ROOF, MAT_RUBBER, MAT_SAND, MAT_STEEL, MAT_STOWAGE, MAT_TEAM, MAT_WOOD,
};
use crate::materials::{MAT_FOLIAGE, MAT_WATER};
use crate::noise::fbm;
use crate::parts::culled;
use crate::sdf::{box_sdf, capsule_sdf, cyl_sdf, rep_lim, rot_z, smin, sphere_sdf, Axis, Scene};
use crate::vec3::Vec3;

/// Meia largura da base quadrada da maquete.
pub const TILE_HALF: f32 = 4.2;
const TILE_THICK: f32 = 0.32;
const SANDBAG_PITCH: f32 = 0.38;
const SANDBAG_LAYER_H: f32 = 0.19;

#[inline]
pub fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Ondulação de chapa: desloca o campo por uma senóide de período `pitch` na coordenada `u`.
#[inline]
pub fn corrugate(d: f32, u: f32, pitch: f32, amp: f32) -> f32 {
    d + amp * (TAU * u / pitch).cos()
}

/// Ponto no referencial local de uma peça em `c` girada de `yaw` (rad; 0 = frente para +y).
#[inline]
pub fn local(p: Vec3, c: Vec3, yaw: f32) -> Vec3 {
    rot_z(p, c, -yaw) - v(c.x, c.y, 0.0)
}

/// Base quadrada da maquete (topo em z = 0).
pub fn tile(p: Vec3, sc: &mut Scene, mat: u8) {
    if mat != MAT_WATER {
        // Terreno com borda irregular (só o contorno em xy é perturbado; o topo fica em z = 0).
        let b = rect2(p, v(0.0, 0.0, 0.0), TILE_HALF - 0.05, TILE_HALF - 0.05);
        let dxy = if b < -0.7 {
            b - 0.55
        } else {
            b - 0.55 * fbm(v(p.x * 0.9, p.y * 0.9, 0.0), 3, 5)
        };
        let dz = (p.z + TILE_THICK).abs() - TILE_THICK;
        sc.add(dxy.max(dz), mat);
        return;
    }
    sc.add(
        box_sdf(
            p,
            v(0.0, 0.0, -TILE_THICK),
            v(TILE_HALF, TILE_HALF, TILE_THICK),
            0.05,
        ),
        mat,
    );
}

/// Placa fina sobre a base (asfalto, pátio, faixa pintada) no retângulo `x.0..x.1 × y.0..y.1`.
pub fn slab(p: Vec3, sc: &mut Scene, x: (f32, f32), y: (f32, f32), h: f32, mat: u8) {
    sc.add(
        box_sdf(
            p,
            v((x.0 + x.1) * 0.5, (y.0 + y.1) * 0.5, h * 0.5),
            v((x.1 - x.0) * 0.5, (y.1 - y.0) * 0.5, h * 0.5),
            0.004,
        ),
        mat,
    );
}

/// Hangar em arco (meio cilindro de chapa ondulada ao longo de y) com portão escuro na face -y
/// emoldurado na cor da equipe.
pub fn quonset(p: Vec3, sc: &mut Scene, c: Vec3, r: f32, hl: f32, roof: u8) {
    if culled(
        p,
        sc,
        v(c.x, c.y, c.z + r * 0.5),
        v(r + 0.1, hl + 0.15, r * 0.5 + 0.1),
    ) {
        return;
    }
    let shell = cyl_sdf(p, c, r, hl, Axis::Y, 0.04).max(c.z - p.z);
    sc.add(corrugate(shell, p.y, 0.24, 0.012), roof);
    let front = c.y - hl;
    let door_h = r * 0.42;
    sc.add(
        box_sdf(
            p,
            v(c.x, front - 0.01, c.z + door_h),
            v(r * 0.58, 0.03, door_h),
            0.01,
        ),
        MAT_GRILLE,
    );
    let frame_outer = box_sdf(
        p,
        v(c.x, front - 0.02, c.z + door_h + 0.04),
        v(r * 0.66, 0.025, door_h + 0.06),
        0.01,
    );
    let frame_inner = box_sdf(
        p,
        v(c.x, front - 0.02, c.z + door_h - 0.1),
        v(r * 0.58, 0.2, door_h + 0.1),
        0.0,
    );
    sc.add(frame_outer.max(-frame_inner), MAT_TEAM);
}

/// Antena: base curta e haste fina de altura `h`.
pub fn mast_pole(p: Vec3, sc: &mut Scene, base: Vec3, h: f32) {
    sc.add(
        capsule_sdf(p, base, base + v(0.0, 0.0, h), 0.018),
        MAT_STEEL,
    );
    sc.add(
        cyl_sdf(p, base + v(0.0, 0.0, 0.05), 0.06, 0.05, Axis::Z, 0.015),
        MAT_METAL,
    );
}

/// Antena parabólica branca de raio `r` com a concavidade voltada para `n`, sobre poste.
pub fn dish(p: Vec3, sc: &mut Scene, c: Vec3, r: f32, n: Vec3, post: f32) {
    if culled(
        p,
        sc,
        v(c.x, c.y, c.z - post * 0.5),
        v(r + 0.12, r + 0.12, r + post * 0.5 + 0.12),
    ) {
        return;
    }
    let n = n.normalize();
    let big = r / 0.6;
    let s = c + n * big;
    let rel = p - s;
    let cap = ((rel.len() - big).abs() - 0.03).max(big * 0.8 + rel.dot(n));
    sc.add(cap, MAT_PAINT);
    sc.add(capsule_sdf(p, c, c + n * (r * 0.85), 0.018), MAT_METAL);
    sc.add((p - (c + n * (r * 0.85))).len() - 0.05, MAT_METAL);
    if post > 0.0 {
        sc.add(
            capsule_sdf(p, v(c.x, c.y, c.z - post), c - n * 0.05, 0.045),
            MAT_METAL,
        );
    }
}

/// Torre de controle: anexo térreo, fuste, cabine envidraçada, laje, antena e parabólica.
pub fn control_tower(p: Vec3, sc: &mut Scene, c: Vec3, h: f32) {
    if culled(
        p,
        sc,
        v(c.x + 0.3, c.y, h * 0.5 + 0.6),
        v(1.3, 1.0, h * 0.5 + 1.1),
    ) {
        return;
    }
    sc.add(
        box_sdf(p, v(c.x + 0.55, c.y + 0.15, 0.42), v(0.7, 0.62, 0.42), 0.03),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(p, v(c.x, c.y, h * 0.5), v(0.36, 0.36, h * 0.5), 0.03),
        MAT_CONCRETE,
    );
    let cab_z = h + 0.32;
    sc.add(
        box_sdf(p, v(c.x, c.y, cab_z), v(0.6, 0.6, 0.3), 0.03),
        MAT_OPTICS,
    );
    let q = v((p.x - c.x).abs(), (p.y - c.y).abs(), p.z);
    sc.add(
        box_sdf(q, v(0.57, 0.57, cab_z), v(0.05, 0.05, 0.3), 0.01),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(p, v(c.x, c.y, cab_z - 0.34), v(0.72, 0.72, 0.05), 0.02),
        MAT_CONCRETE,
    );
    sc.add(
        box_sdf(p, v(c.x, c.y, cab_z + 0.36), v(0.74, 0.74, 0.07), 0.02),
        MAT_CONCRETE,
    );
    mast_pole(p, sc, v(c.x + 0.4, c.y + 0.4, cab_z + 0.43), 0.9);
    dish(
        p,
        sc,
        v(c.x - 0.2, c.y + 0.15, cab_z + 0.78),
        0.26,
        v(-0.6, -0.7, 0.5),
        0.35,
    );
}

/// Contêiner de 1,24 × 0,52 × 0,54 com laterais onduladas; `c` = centro da base.
pub fn container(p: Vec3, sc: &mut Scene, c: Vec3, along_x: bool, mat: u8) {
    let h = if along_x {
        v(0.62, 0.26, 0.27)
    } else {
        v(0.26, 0.62, 0.27)
    };
    let cc = v(c.x, c.y, c.z + h.z);
    if culled(p, sc, cc, h + v(0.03, 0.03, 0.03)) {
        return;
    }
    let u = if along_x { p.x } else { p.y };
    sc.add(corrugate(box_sdf(p, cc, h, 0.015), u, 0.1, 0.006), mat);
}

/// Tanque horizontal de combustível sobre dois berços. `c` = centro no chão.
pub fn fuel_tank(p: Vec3, sc: &mut Scene, c: Vec3, r: f32, hl: f32, along_x: bool, mat: u8) {
    let ext = if along_x {
        v(hl + 0.1, r + 0.1, r + 0.2)
    } else {
        v(r + 0.1, hl + 0.1, r + 0.2)
    };
    if culled(p, sc, v(c.x, c.y, c.z + r * 0.5 + 0.1), ext) {
        return;
    }
    let center = v(c.x, c.y, c.z + r + 0.14);
    let axis = if along_x { Axis::X } else { Axis::Y };
    sc.add(cyl_sdf(p, center, r, hl, axis, r * 0.45), mat);
    let (u, w) = if along_x {
        (p.x - c.x, p.y - c.y)
    } else {
        (p.y - c.y, p.x - c.x)
    };
    let lu = rep_lim(u, hl * 1.2, 2);
    let cradle = box_sdf(
        v(lu, w, p.z - c.z),
        v(0.0, 0.0, 0.16),
        v(0.07, r * 0.75, 0.16),
        0.02,
    );
    sc.add(cradle, MAT_CONCRETE);
    let band = cyl_sdf(p, center, r + 0.012, hl, axis, 0.0).max(lu.abs() - 0.035);
    sc.add(band, MAT_METAL);
}

/// Pilha de caixotes de madeira: `nx × ny` na base e uma camada menor por cima.
pub fn crate_pile(p: Vec3, sc: &mut Scene, c: Vec3, nx: usize, ny: usize) {
    let s = 0.46;
    let ext = v(nx as f32 * s * 0.5 + 0.05, ny as f32 * s * 0.5 + 0.05, 0.6);
    if culled(p, sc, v(c.x, c.y, c.z + 0.45), ext) {
        return;
    }
    let lx = rep_lim(p.x - c.x, s, nx);
    let ly = rep_lim(p.y - c.y, s, ny);
    sc.add(
        box_sdf(
            v(lx, ly, p.z - c.z),
            v(0.0, 0.0, 0.21),
            v(0.21, 0.21, 0.21),
            0.02,
        ),
        MAT_WOOD,
    );
    if nx > 1 {
        let lx2 = rep_lim(p.x - c.x, s, nx - 1);
        let ly2 = rep_lim(p.y - c.y, s, ny.max(2) - 1);
        sc.add(
            box_sdf(
                v(lx2, ly2, p.z - c.z),
                v(0.0, 0.0, 0.63),
                v(0.2, 0.2, 0.2),
                0.02,
            ),
            MAT_WOOD,
        );
    }
}

/// Rodas de um veículo pequeno (eixo x, bitola `half_track`) nos eixos `ys`, em coordenadas locais.
pub fn wheel_set(l: Vec3, sc: &mut Scene, ys: &[f32], half_track: f32, r: f32) {
    let q = v(l.x.abs(), l.y, l.z);
    for &y in ys {
        sc.add(
            cyl_sdf(q, v(half_track, y, r), r, 0.07, Axis::X, 0.03),
            MAT_RUBBER,
        );
    }
}

/// Caminhão militar (cabine + carroceria de lona) virado para `yaw`.
pub fn truck(p: Vec3, sc: &mut Scene, c: Vec3, yaw: f32) {
    if culled(p, sc, v(c.x, c.y, 0.5), v(1.05, 1.05, 0.55)) {
        return;
    }
    let l = local(p, c, yaw);
    sc.add(
        box_sdf(l, v(0.0, 0.0, 0.32), v(0.3, 0.95, 0.07), 0.02),
        MAT_METAL,
    );
    sc.add(
        box_sdf(l, v(0.0, 0.64, 0.6), v(0.33, 0.27, 0.27), 0.05),
        MAT_HULL,
    );
    sc.add(
        box_sdf(l, v(0.0, 0.9, 0.7), v(0.27, 0.025, 0.1), 0.01),
        MAT_OPTICS,
    );
    sc.add(
        box_sdf(l, v(0.0, -0.3, 0.68), v(0.36, 0.6, 0.3), 0.09),
        MAT_STOWAGE,
    );
    wheel_set(l, sc, &[0.62, -0.18, -0.62], 0.3, 0.17);
}

/// Parâmetros de um galpão de duas águas (cumeeira ao longo de x).
#[derive(Clone, Copy, Debug)]
pub struct Hall {
    pub c: Vec3,
    pub hx: f32,
    pub hy: f32,
    pub wall_h: f32,
    pub roof_h: f32,
    pub wall: u8,
    pub roof: u8,
}

impl Hall {
    /// Distância (aproximada) ao plano do telhado; negativa abaixo dele.
    pub fn roof_plane(&self, p: Vec3) -> f32 {
        let slope = self.roof_h / self.hy;
        let top = self.wall_h + self.roof_h - slope * (p.y - self.c.y).abs();
        (p.z - top) / (1.0 + slope * slope).sqrt()
    }
}

/// Galpão de duas águas: paredes, oitões, telhado de chapa ondulada com beiral e friso da equipe.
pub fn gable_hall(p: Vec3, sc: &mut Scene, h: &Hall) {
    let top = h.wall_h + h.roof_h;
    let c = h.c;
    if culled(
        p,
        sc,
        v(c.x, c.y, top * 0.5),
        v(h.hx + 0.3, h.hy + 0.3, top * 0.5 + 0.1),
    ) {
        return;
    }
    let plane = h.roof_plane(p);
    let body = box_sdf(p, v(c.x, c.y, top * 0.5), v(h.hx, h.hy, top * 0.5), 0.02).max(plane);
    sc.add(body, h.wall);
    let roof = ((plane - 0.04).abs() - 0.05)
        .max((p.x - c.x).abs() - (h.hx + 0.14))
        .max((p.y - c.y).abs() - (h.hy + 0.18));
    sc.add(corrugate(roof, p.x, 0.16, 0.01), h.roof);
    let trim_z = h.wall_h - 0.1;
    let trim = box_sdf(
        p,
        v(c.x, c.y, trim_z),
        v(h.hx + 0.02, h.hy + 0.02, 0.06),
        0.0,
    )
    .max(-box_sdf(
        p,
        v(c.x, c.y, trim_z),
        v(h.hx - 0.05, h.hy - 0.05, 0.2),
        0.0,
    ));
    sc.add(trim, MAT_TEAM);
}

/// Fileira de sacos de areia ao longo de x (`along_x`) ou y, de `span.0` a `span.1`, na posição
/// `w` do outro eixo, com `layers` camadas desencontradas.
pub fn sandbag_wall(
    p: Vec3,
    sc: &mut Scene,
    along_x: bool,
    span: (f32, f32),
    w: f32,
    layers: usize,
) {
    let (a, b) = span;
    let mid = (a + b) * 0.5;
    let half = (b - a) * 0.5;
    let top = layers as f32 * SANDBAG_LAYER_H;
    let (bc, bh) = if along_x {
        (v(mid, w, top * 0.5), v(half + 0.1, 0.3, top * 0.5 + 0.08))
    } else {
        (v(w, mid, top * 0.5), v(0.3, half + 0.1, top * 0.5 + 0.08))
    };
    if culled(p, sc, bc, bh) {
        return;
    }
    let n = ((b - a) / SANDBAG_PITCH).round().max(1.0) as usize;
    let pitch = (b - a) / n as f32;
    let (u, wv) = if along_x { (p.x, p.y) } else { (p.y, p.x) };
    for layer in 0..layers {
        let cnt = if layer % 2 == 1 {
            n.saturating_sub(1)
        } else {
            n
        };
        if cnt == 0 {
            continue;
        }
        let z = 0.1 + layer as f32 * SANDBAG_LAYER_H;
        let lu = rep_lim(u - mid, pitch, cnt);
        let (lp, h) = if along_x {
            (v(lu, wv - w, p.z - z), v(pitch * 0.5 - 0.01, 0.2, 0.1))
        } else {
            (v(wv - w, lu, p.z - z), v(0.2, pitch * 0.5 - 0.01, 0.1))
        };
        sc.add(box_sdf(lp, v(0.0, 0.0, 0.0), h, 0.075), MAT_SAND);
    }
}

/// Distância 2D (com sinal) ao retângulo de meias medidas `(hx, hy)` centrado em `c`.
fn rect2(p: Vec3, c: Vec3, hx: f32, hy: f32) -> f32 {
    let qx = (p.x - c.x).abs() - hx;
    let qy = (p.y - c.y).abs() - hy;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0)
}

/// Cerca de alambrado no perímetro de um retângulo: postes, três fios e concertina no topo.
pub fn fence(p: Vec3, sc: &mut Scene, c: Vec3, hx: f32, hy: f32, h: f32) {
    let outline = rect2(p, c, hx, hy).abs();
    if (outline - 0.15).max(p.z - h - 0.25) > sc.d {
        return;
    }
    // Arame galvanizado claro e fino: no tamanho do mapa a cerca deve sumir, não virar grade preta.
    for z in [0.45, h - 0.04] {
        let d = (outline * outline + (p.z - z) * (p.z - z)).sqrt() - 0.009;
        sc.add(d, MAT_ROOF);
    }
    let coil_z = h + 0.08;
    let coil = (outline * outline + (p.z - coil_z) * (p.z - coil_z)).sqrt() - 0.06;
    sc.add(coil.abs() - 0.008, MAT_ROOF);
    let spacing = 1.1;
    let nx = ((2.0 * hx) / spacing).round().max(1.0) as usize + 1;
    let ny = ((2.0 * hy) / spacing).round().max(1.0) as usize + 1;
    let px = rep_lim(p.x - c.x, 2.0 * hx / (nx - 1) as f32, nx);
    let py = rep_lim(p.y - c.y, 2.0 * hy / (ny - 1) as f32, ny);
    let ey = (p.y - c.y).abs() - hy;
    let ex = (p.x - c.x).abs() - hx;
    let post_xy = (px * px + ey * ey).sqrt().min((py * py + ex * ex).sqrt()) - 0.025;
    sc.add(
        post_xy.max((p.z - h * 0.5 - 0.05).abs() - h * 0.5 - 0.05),
        MAT_ROOF,
    );
}

/// Torre de vigia de madeira: quatro pernas, plataforma, guarda-corpo, telhado e holofote.
pub fn watch_tower(p: Vec3, sc: &mut Scene, c: Vec3, h: f32) {
    if culled(
        p,
        sc,
        v(c.x, c.y, (h + 1.2) * 0.5),
        v(0.75, 0.75, (h + 1.2) * 0.5 + 0.1),
    ) {
        return;
    }
    let q = v((p.x - c.x).abs(), (p.y - c.y).abs(), p.z);
    sc.add(
        capsule_sdf(q, v(0.45, 0.45, 0.0), v(0.32, 0.32, h), 0.055),
        MAT_WOOD,
    );
    let brace = capsule_sdf(q, v(0.44, 0.0, h * 0.15), v(0.36, 0.0, h * 0.8), 0.03).min(
        capsule_sdf(q, v(0.0, 0.44, h * 0.15), v(0.0, 0.36, h * 0.8), 0.03),
    );
    sc.add(brace, MAT_WOOD);
    sc.add(
        box_sdf(p, v(c.x, c.y, h), v(0.48, 0.48, 0.045), 0.01),
        MAT_WOOD,
    );
    let rail = (box_sdf(p, v(c.x, c.y, h + 0.22), v(0.46, 0.46, 0.18), 0.01).abs() - 0.025)
        .max(p.z - (h + 0.4));
    sc.add(rail, MAT_WOOD);
    sc.add(
        box_sdf(q, v(0.42, 0.42, h + 0.55), v(0.035, 0.035, 0.55), 0.0),
        MAT_WOOD,
    );
    let roof_base = h + 1.08;
    let roof = (q.x.max(q.y) * 0.55 + p.z - (roof_base + 0.36)).max(roof_base - p.z);
    sc.add(roof, MAT_WOOD);
    sc.add(
        cyl_sdf(
            p,
            v(c.x - 0.2, c.y - 0.2, h + 0.5),
            0.09,
            0.07,
            Axis::Z,
            0.02,
        ),
        MAT_LAMP,
    );
}

/// Torre treliçada afunilada (pernas + anéis) com luz de sinalização no topo.
pub fn lattice_mast(p: Vec3, sc: &mut Scene, base: Vec3, h: f32, w: f32) {
    if culled(
        p,
        sc,
        base + v(0.0, 0.0, h * 0.5 + 0.2),
        v(w + 0.1, w + 0.1, h * 0.5 + 0.35),
    ) {
        return;
    }
    let q = v((p.x - base.x).abs(), (p.y - base.y).abs(), p.z - base.z);
    let top_w = w * 0.35;
    sc.add(
        capsule_sdf(q, v(w, w, 0.0), v(top_w, top_w, h), 0.024),
        MAT_STEEL,
    );
    let n = (h / 0.42).floor().max(1.0) as usize;
    let step = h / n as f32;
    let zr = q.z - rep_lim(q.z - step * 0.5 * (n as f32), step, n);
    let wz = w + (top_w - w) * (zr / h).clamp(0.0, 1.0);
    let ring = ((q.x.max(q.y) - wz).abs() - 0.014)
        .max((q.z - zr).abs() - 0.014)
        .max(q.x.min(q.y) - wz);
    sc.add(ring, MAT_STEEL);
    sc.add(
        capsule_sdf(q, v(0.0, 0.0, h), v(0.0, 0.0, h + 0.45), 0.02),
        MAT_STEEL,
    );
    sc.add((q - v(0.0, 0.0, h + 0.47)).len() - 0.05, MAT_LAMP_RED);
}

/// Mastro com bandeira da equipe tremulando ao longo de +x.
pub fn flag(p: Vec3, sc: &mut Scene, base: Vec3, h: f32) {
    if culled(
        p,
        sc,
        base + v(0.45, 0.0, h * 0.5),
        v(0.6, 0.2, h * 0.5 + 0.1),
    ) {
        return;
    }
    sc.add(capsule_sdf(p, base, base + v(0.0, 0.0, h), 0.03), MAT_STEEL);
    let u = p.x - base.x;
    let wave = 0.06 * (u * 5.5).sin() * (u / 0.85).clamp(0.0, 1.0);
    let cloth = box_sdf(
        v(p.x, p.y - wave, p.z),
        base + v(0.44, 0.0, h - 0.24),
        v(0.42, 0.018, 0.24),
        0.01,
    );
    sc.add(cloth * 0.8, MAT_TEAM);
}

/// Barraca de lona (prisma) com cumeeira ao longo de y e entrada escura na face -y.
pub fn tent(p: Vec3, sc: &mut Scene, c: Vec3, hx: f32, hy: f32, h: f32) {
    if culled(
        p,
        sc,
        v(c.x, c.y, h * 0.5),
        v(hx + 0.1, hy + 0.1, h * 0.5 + 0.1),
    ) {
        return;
    }
    let slope = h / hx;
    let norm = (1.0 + slope * slope).sqrt();
    let prism = (((p.x - c.x).abs() * slope + p.z - h) / norm)
        .max((p.y - c.y).abs() - hy)
        .max(-p.z);
    sc.add(prism, MAT_STOWAGE);
    let door = (((p.x - c.x).abs() * slope + p.z - h * 0.7) / norm)
        .max(-p.z)
        .max((p.y - (c.y - hy)).abs() - 0.02);
    sc.add(door, MAT_GRILLE);
}

/// Árvore vista de cima: copa de três esferas fundidas (raio `r`) e tronco curto.
pub fn tree(p: Vec3, sc: &mut Scene, c: Vec3, r: f32) {
    if culled(p, sc, v(c.x, c.y, r * 1.1), v(r * 1.35, r * 1.35, r * 1.2)) {
        return;
    }
    sc.add(
        cyl_sdf(p, v(c.x, c.y, r * 0.45), 0.05, r * 0.45, Axis::Z, 0.0),
        MAT_WOOD,
    );
    let a = sphere_sdf(p, v(c.x, c.y, r), r);
    let b = sphere_sdf(p, v(c.x + r * 0.45, c.y - r * 0.2, r * 0.85), r * 0.7);
    let d = sphere_sdf(p, v(c.x - r * 0.4, c.y + r * 0.3, r * 0.9), r * 0.65);
    sc.add(smin(smin(a, b, 0.2), d, 0.2), MAT_FOLIAGE);
}

/// Unidade de ar-condicionado / exaustor de telhado: caixa metálica com ventoinha escura.
pub fn hvac(p: Vec3, sc: &mut Scene, c: Vec3, hx: f32, hy: f32, h: f32) {
    if culled(
        p,
        sc,
        v(c.x, c.y, c.z + h * 0.5),
        v(hx + 0.05, hy + 0.05, h * 0.5 + 0.05),
    ) {
        return;
    }
    sc.add(
        box_sdf(p, v(c.x, c.y, c.z + h * 0.5), v(hx, hy, h * 0.5), 0.015),
        MAT_METAL,
    );
    sc.add(
        cyl_sdf(
            p,
            v(c.x, c.y, c.z + h + 0.005),
            hx.min(hy) * 0.62,
            0.012,
            Axis::Z,
            0.0,
        ),
        MAT_GRILLE,
    );
}

/// Galpão de duas águas girado 90° (cumeeira ao longo de y) em torno do próprio centro.
pub fn gable_hall_y(p: Vec3, sc: &mut Scene, h: &Hall) {
    let c = h.c;
    let q = v(c.x + (p.y - c.y), c.y - (p.x - c.x), p.z);
    gable_hall(q, sc, h);
}

/// Muro baixo de concreto no perímetro de um retângulo, com um portão na face sul (-y):
/// `gap = (deslocamento em x do centro do portão, meia largura)`.
#[allow(clippy::too_many_arguments)]
pub fn perimeter_wall(
    p: Vec3,
    sc: &mut Scene,
    c: Vec3,
    hx: f32,
    hy: f32,
    t: f32,
    h: f32,
    gap: (f32, f32),
) {
    let ring = rect2(p, c, hx, hy).abs() - t;
    let g = box_sdf(p, v(c.x + gap.0, c.y - hy, h * 0.5), v(gap.1, 0.6, h), 0.0);
    sc.add(ring.max(p.z - h).max(-p.z).max(-g), MAT_CONCRETE);
}

/// Marcação pintada na cor da equipe sobre o chão (visível de cima).
pub fn team_pad(p: Vec3, sc: &mut Scene, c: Vec3, hx: f32, hy: f32) {
    sc.add(
        box_sdf(p, v(c.x, c.y, 0.04), v(hx, hy, 0.012), 0.0),
        MAT_TEAM,
    );
}

/// Linhas de vaga de estacionamento (paralelas a y) de `x0` a `x1`, `n` vagas, centradas em `yc`.
pub fn parking_lines(p: Vec3, sc: &mut Scene, x0: f32, x1: f32, yc: f32, half_len: f32, n: usize) {
    let pitch = (x1 - x0) / n as f32;
    let lx = rep_lim(p.x - (x0 + x1) * 0.5, pitch, n + 1);
    sc.add(
        box_sdf(
            v(lx, p.y - yc, p.z),
            v(0.0, 0.0, 0.03),
            v(0.025, half_len, 0.012),
            0.0,
        ),
        MAT_PAINT,
    );
}
