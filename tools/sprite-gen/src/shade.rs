//! Ray marching ortográfico, iluminação (chave + preenchimento + céu), sombras suaves, AO,
//! curvatura (desgaste de arestas e cavidades), poeira, linhas de contorno e downsample.

use image::{GrayImage, Luma, Rgba, RgbaImage};
use rayon::prelude::*;

use crate::camera::{OrthoCamera, DEFAULT_ELEV_DEG};
use crate::materials::{
    material_for, CamoPalette, Material, DUST_COLOR, MAT_ASPHALT, MAT_CONCRETE, MAT_DIRT,
    MAT_FOLIAGE, MAT_GRASS, MAT_GRAVEL, MAT_OLIVE_ROOF, MAT_ROOF, MAT_WATER,
};
use crate::noise::fbm;
use crate::sdf::{rep, Scene};
use crate::vec3::Vec3;

const MARCH_STEPS: u32 = 160;
const HIT_EPS: f32 = 0.0025;
const SHADOW_STEPS: u32 = 32;
const SHADOW_SHARPNESS: f32 = 11.0;
const AO_SAMPLES: u32 = 5;
const AO_STEP: f32 = 0.07;
const AO_STRENGTH: f32 = 2.4;
const CURV_H: f32 = 0.035;
const EXPOSURE: f32 = 1.0;
/// Escurecimento das linhas internas (descontinuidade de profundidade).
const LINE_DARKEN: f32 = 0.55;
/// Escurecimento da borda interna da silhueta na resolução final.
const RIM_DARKEN: f32 = 0.35;

#[derive(Clone, Copy, Debug)]
pub struct RenderConfig {
    pub size: u32,
    pub ss: u32,
    pub span: f32,
    pub elev_deg: f32,
    pub palette: CamoPalette,
    /// Visão de satélite: sem contornos, textura de solo/telhado, sombras longas e névoa leve.
    pub satellite: bool,
}

impl RenderConfig {
    pub const fn new(size: u32, ss: u32, span: f32, palette: CamoPalette) -> Self {
        Self {
            size,
            ss,
            span,
            elev_deg: DEFAULT_ELEV_DEG,
            palette,
            satellite: false,
        }
    }

    /// Ativa (ou não) o acabamento de imagem de satélite.
    pub const fn with_satellite(mut self, on: bool) -> Self {
        self.satellite = on;
        self
    }

    /// Mesma configuração com outra elevação de câmera (graus).
    pub const fn with_elev(mut self, elev_deg: f32) -> Self {
        self.elev_deg = elev_deg;
        self
    }

    /// Mesma configuração com outro meio-vão ortográfico (enquadramento).
    pub const fn with_span(mut self, span: f32) -> Self {
        self.span = span;
        self
    }
}

pub struct RenderedSprite {
    pub rgba: RgbaImage,
    pub mask: GrayImage,
}

#[derive(Clone, Copy, Default)]
struct HiPixel {
    col: Vec3,
    alpha: f32,
    team: f32,
    depth: f32,
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a * (1.0 - t) + b * t
}

/// Curva de tom fílmica (aproximação ACES) por canal.
#[inline]
fn tonemap(c: f32) -> f32 {
    let x = (c * EXPOSURE).max(0.0);
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
}

struct Lighting {
    light_dir: Vec3,
    fill_dir: Vec3,
    half_vec: Vec3,
    sky: Vec3,
    ground: Vec3,
    key: Vec3,
    fill: Vec3,
}

impl Lighting {
    fn new(cam: &OrthoCamera, satellite: bool) -> Self {
        if satellite {
            // Sol mais baixo (sombras longas projetadas no chão), ambiente azulado e discreto.
            let light_dir = Vec3::new(-0.52, -0.40, 0.68).normalize();
            return Self {
                light_dir,
                fill_dir: Vec3::new(0.70, 0.25, 0.45).normalize(),
                half_vec: (light_dir - cam.fwd).normalize(),
                sky: Vec3::new(0.30, 0.36, 0.46),
                ground: Vec3::new(0.18, 0.16, 0.12),
                key: Vec3::new(1.30, 1.20, 1.00),
                fill: Vec3::new(0.05, 0.06, 0.08),
            };
        }
        let light_dir = Vec3::new(-0.45, -0.35, 0.82).normalize();
        Self {
            light_dir,
            fill_dir: Vec3::new(0.70, 0.25, 0.45).normalize(),
            half_vec: (light_dir - cam.fwd).normalize(),
            sky: Vec3::new(0.40, 0.46, 0.56),
            ground: Vec3::new(0.20, 0.17, 0.12),
            key: Vec3::new(1.20, 1.10, 0.92),
            fill: Vec3::new(0.16, 0.19, 0.24),
        }
    }
}

/// Albedo com sujeira por ruído, poeira na parte baixa e lascas de tinta nas arestas.
fn surface_albedo(mat: &Material, pm: Vec3, nm: Vec3, convex: f32) -> Vec3 {
    let mottle = fbm(pm * 1.8, 4, 11);
    let grime = fbm(pm * 8.0, 3, 23);
    let mut albedo = mat.base;
    if !mat.plain {
        albedo = albedo * (0.84 + 0.32 * mottle);
        // Escorrimento vertical de sujeira nas faces laterais
        if nm.z.abs() < 0.6 {
            let streak = fbm(Vec3::new(pm.x * 4.0, pm.y * 4.0, pm.z * 0.7), 3, 37);
            albedo = albedo * (1.0 - 0.18 * smoothstep(0.45, 0.8, streak));
        }
    }
    let low = smoothstep(1.05, 0.05, pm.z);
    let dust =
        (mat.dust * (low * (0.55 + 0.6 * grime) + 0.10 * nm.z.max(0.0) * grime)).clamp(0.0, 0.85);
    albedo = mix(albedo, DUST_COLOR, dust * 0.85);
    let chip = Vec3::new(0.07, 0.064, 0.048) * (mat.wear * convex * (0.45 + 0.7 * grime));
    albedo + chip
}

/// Albedo de imagem de satélite: textura vem do plano xy (visto de cima), sem sujeira vertical
/// nem lascas de tinta; solo, vegetação, telhados e asfalto ganham granulação própria.
fn satellite_albedo(mat: &Material, id: u8, pm: Vec3) -> Vec3 {
    let q = Vec3::new(pm.x, pm.y, 0.0);
    let fine = fbm(q * 22.0, 2, 53);
    let mid = fbm(q * 5.0, 3, 61);
    let broad = fbm(q * 0.9, 4, 71);
    let base = mat.base;
    let a = match id {
        MAT_GRASS => {
            let dry = mix(
                base,
                Vec3::new(0.19, 0.16, 0.08),
                smoothstep(0.35, 0.75, broad),
            );
            dry * (0.72 + 0.56 * mid)
        }
        MAT_DIRT => {
            let patch = mix(
                base,
                Vec3::new(0.11, 0.09, 0.06),
                smoothstep(0.40, 0.80, mid),
            );
            // Trilhas de pneu: faixas escuras alongadas em x.
            let track = smoothstep(
                0.58,
                0.78,
                fbm(Vec3::new(q.x * 0.5, q.y * 6.0, 0.0), 3, 109),
            );
            patch * (0.80 + 0.40 * broad) * (1.0 - 0.30 * track)
        }
        MAT_FOLIAGE => base * (0.50 + 1.00 * fbm(pm * 9.0, 3, 83)),
        MAT_ASPHALT => {
            // Manchas de óleo e remendos de asfalto.
            let oil = smoothstep(0.62, 0.80, fbm(q * 2.5, 3, 101));
            base * (0.80 + 0.40 * fine) * (1.0 - 0.45 * oil) * (0.85 + 0.30 * broad)
        }
        MAT_GRAVEL => {
            let stain = smoothstep(0.60, 0.80, fbm(q * 2.0, 3, 103));
            base * (0.85 + 0.30 * fine) * (1.0 - 0.35 * stain)
        }
        MAT_CONCRETE | MAT_ROOF | MAT_OLIVE_ROOF => {
            // Juntas de placa/painel a cada 0,55 e manchas de intemperismo.
            let sx = smoothstep(0.012, 0.0, rep(pm.x, 0.55).abs());
            let sy = smoothstep(0.012, 0.0, rep(pm.y, 0.55).abs());
            let weather = smoothstep(0.55, 0.80, fbm(q * 1.6, 3, 107));
            base * (0.88 + 0.24 * mid) * (1.0 - 0.22 * sx.max(sy)) * (1.0 - 0.25 * weather)
        }
        MAT_WATER => base * (0.75 + 0.60 * fbm(q * 3.0, 3, 97)),
        _ => base * (0.88 + 0.24 * mid),
    };
    a * (0.94 + 0.12 * fine)
}

/// Renderiza um modelo SDF (`Fn(Vec3, &mut Scene)`) na orientação `yaw_deg`.
pub fn render_model<F>(model: &F, yaw_deg: f32, cfg: RenderConfig) -> RenderedSprite
where
    F: Fn(Vec3, &mut Scene) + Sync,
{
    let n = cfg.size * cfg.ss;
    let n_usize = n as usize;
    let cam = OrthoCamera::new(yaw_deg, cfg.span, cfg.elev_deg);
    let sat = cfg.satellite;
    let lit = Lighting::new(&cam, sat);

    let eval_scene = |p: Vec3| -> Scene {
        let mut sc = Scene::new();
        model(cam.to_model(p), &mut sc);
        sc
    };
    let eval_dist = |p: Vec3| -> f32 { eval_scene(p).d };

    let shade_hit = |p: Vec3, t: f32| -> HiPixel {
        let k = 0.004f32;
        let v0 = Vec3::new(k, -k, -k);
        let v1 = Vec3::new(-k, -k, k);
        let v2 = Vec3::new(-k, k, -k);
        let v3 = Vec3::new(k, k, k);
        let nrm = (v0 * eval_dist(p + v0)
            + v1 * eval_dist(p + v1)
            + v2 * eval_dist(p + v2)
            + v3 * eval_dist(p + v3))
        .normalize();

        let sc = eval_scene(p);
        let mat = material_for(sc.mat, cfg.palette);

        // Curvatura média aproximada pelo laplaciano do campo de distância
        let h = CURV_H;
        let lap = (eval_dist(p + Vec3::new(h, 0.0, 0.0))
            + eval_dist(p - Vec3::new(h, 0.0, 0.0))
            + eval_dist(p + Vec3::new(0.0, h, 0.0))
            + eval_dist(p - Vec3::new(0.0, h, 0.0))
            + eval_dist(p + Vec3::new(0.0, 0.0, h))
            + eval_dist(p - Vec3::new(0.0, 0.0, h))
            - 6.0 * sc.d)
            / (h * h);
        let convex = (lap * 0.030).clamp(0.0, 1.0);
        let concave = (-lap * 0.028).clamp(0.0, 1.0);

        // Sombra suave
        let sharp = if sat { 18.0 } else { SHADOW_SHARPNESS };
        let mut res = 1.0f32;
        let mut tt = 0.04f32;
        let shadow_org = p + nrm * 0.02;
        for _ in 0..SHADOW_STEPS {
            let d = eval_dist(shadow_org + lit.light_dir * tt);
            res = res.min(sharp * d / tt.max(1e-3));
            if res < 0.01 {
                break;
            }
            tt += d.clamp(0.03, 0.45);
        }
        let shadow = res.clamp(0.0, 1.0);

        // Oclusão ambiente
        let mut ao_acc = 0.0f32;
        let mut w_ao = 0.6f32;
        for i in 1..=AO_SAMPLES {
            let hh = AO_STEP * i as f32;
            ao_acc += (hh - eval_dist(p + nrm * hh)).max(0.0) * w_ao;
            w_ao *= 0.6;
        }
        let ao = (1.0 - AO_STRENGTH * ao_acc).clamp(0.12, 1.0);

        let pm = cam.to_model(p);
        let nm = cam.to_model(nrm);
        let albedo = if sat {
            satellite_albedo(&mat, sc.mat, pm)
        } else {
            surface_albedo(&mat, pm, nm, convex)
        };
        let cavity = 1.0 - 0.6 * concave;

        let ndl = nrm.dot(lit.light_dir).max(0.0);
        let ndf = nrm.dot(lit.fill_dir).max(0.0);
        let hemi = nrm.z * 0.5 + 0.5;
        let amb = (lit.sky * hemi + lit.ground * (1.0 - hemi)) * (0.62 * ao * cavity);
        let diffuse = amb + lit.key * (ndl * shadow) + lit.fill * (ndf * ao);
        let spec_amt = nrm.dot(lit.half_vec).max(0.0).powf(mat.gloss)
            * mat.spec
            * shadow
            * (0.6 + 0.8 * convex)
            * if sat { 0.5 } else { 1.0 };
        let rim_k = if sat { 0.0 } else { 0.10 };
        let rim = (1.0 - nrm.dot(-cam.fwd)).clamp(0.0, 1.0).powi(4) * rim_k * ao;

        let col = albedo.mul_elem(diffuse) + lit.key * spec_amt + lit.sky * rim;
        HiPixel {
            col,
            alpha: 1.0,
            team: if mat.is_team { 1.0 } else { 0.0 },
            depth: t,
        }
    };

    // Passagem 1 (paralela por linha): ray marching + shading em alta resolução
    let hi: Vec<HiPixel> = (0..n)
        .into_par_iter()
        .flat_map_iter(|py| {
            (0..n).map(move |px| {
                let org = cam.ray_origin(px, py, n);
                let mut t = 0.0f32;
                for _ in 0..MARCH_STEPS {
                    let d = eval_dist(org + cam.fwd * t);
                    if d < HIT_EPS {
                        return shade_hit(org + cam.fwd * t, t);
                    }
                    t += d * 0.9;
                    if t > 60.0 {
                        break;
                    }
                }
                HiPixel::default()
            })
        })
        .collect();

    let hi_px = finish_hi_res(&hi, n_usize, sat);
    let (mut rgba, mask) = downsample(&hi_px, &hi, n_usize, cfg.size, cfg.ss as usize);
    if !sat {
        darken_silhouette_rim(&mut rgba);
    }
    RenderedSprite { rgba, mask }
}

/// Linhas internas por descontinuidade de profundidade + tone mapping + gama (pré-multiplicado).
fn finish_hi_res(hi: &[HiPixel], n: usize, sat: bool) -> Vec<[f32; 4]> {
    (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % n, i / n);
            let c = hi[i];
            if c.alpha <= 0.0 {
                return [0.0; 4];
            }
            let depth_at = |xx: usize, yy: usize| {
                let q = hi[yy * n + xx];
                if q.alpha > 0.0 {
                    q.depth
                } else {
                    c.depth + 3.0
                }
            };
            let mut edge = 0.0f32;
            if !sat && x > 0 && x + 1 < n {
                let d2 = depth_at(x - 1, y) + depth_at(x + 1, y) - 2.0 * c.depth;
                edge = edge.max(smoothstep(0.06, 0.20, d2.abs()));
            }
            if !sat && y > 0 && y + 1 < n {
                let d2 = depth_at(x, y - 1) + depth_at(x, y + 1) - 2.0 * c.depth;
                edge = edge.max(smoothstep(0.06, 0.20, d2.abs()));
            }
            let k = 1.0 - LINE_DARKEN * edge;
            let inv_gamma = 1.0 / 2.2;
            let ch = |v: f32| tonemap(v * k).powf(inv_gamma);
            let mut rgb = [ch(c.col.x), ch(c.col.y), ch(c.col.z)];
            if sat {
                // Dessaturação leve + véu atmosférico, como em imagem orbital.
                let l = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
                for v in rgb.iter_mut() {
                    let d = l + (*v - l) * 0.82;
                    *v = (d * 0.94 + 0.045).clamp(0.0, 1.0);
                }
            }
            [rgb[0], rgb[1], rgb[2], 1.0]
        })
        .collect()
}

/// Downsample por média (box filter ss × ss) e des-pré-multiplicação.
fn downsample(
    hi_px: &[[f32; 4]],
    hi: &[HiPixel],
    n: usize,
    size: u32,
    ss: usize,
) -> (RgbaImage, GrayImage) {
    let inv_area = 1.0 / (ss * ss) as f32;
    let mut rgba = RgbaImage::new(size, size);
    let mut mask = GrayImage::new(size, size);
    for oy in 0..size as usize {
        for ox in 0..size as usize {
            let mut acc = [0.0f32; 4];
            let mut sm = 0.0f32;
            for dy in 0..ss {
                let row_off = (oy * ss + dy) * n + ox * ss;
                for dx in 0..ss {
                    let p = hi_px[row_off + dx];
                    for (a, v) in acc.iter_mut().zip(p) {
                        *a += v;
                    }
                    sm += hi[row_off + dx].team;
                }
            }
            let sa = acc[3] * inv_area;
            let un = |v: f32| {
                if sa > 0.0 {
                    (v * inv_area / sa.max(1e-6)).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            };
            rgba.put_pixel(
                ox as u32,
                oy as u32,
                Rgba([
                    (un(acc[0]) * 255.0).round() as u8,
                    (un(acc[1]) * 255.0).round() as u8,
                    (un(acc[2]) * 255.0).round() as u8,
                    (sa.clamp(0.0, 1.0) * 255.0).round() as u8,
                ]),
            );
            mask.put_pixel(
                ox as u32,
                oy as u32,
                Luma([((sm * inv_area).clamp(0.0, 1.0) * 255.0).round() as u8]),
            );
        }
    }
    (rgba, mask)
}

/// Escurece a borda interna da silhueta (contorno nítido de 1 px na resolução final).
fn darken_silhouette_rim(img: &mut RgbaImage) {
    let (w, h) = img.dimensions();
    let src = img.clone();
    let alpha = |x: i64, y: i64| -> f32 {
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            0.0
        } else {
            src.get_pixel(x as u32, y as u32).0[3] as f32 / 255.0
        }
    };
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if alpha(x, y) <= 0.0 {
                continue;
            }
            let min_n = alpha(x - 1, y)
                .min(alpha(x + 1, y))
                .min(alpha(x, y - 1))
                .min(alpha(x, y + 1));
            let k = 1.0 - RIM_DARKEN * (1.0 - min_n).clamp(0.0, 1.0);
            let px = img.get_pixel_mut(x as u32, y as u32);
            for ch in px.0.iter_mut().take(3) {
                *ch = (*ch as f32 * k).round() as u8;
            }
        }
    }
}
