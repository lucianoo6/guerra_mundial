//! Testes de aceite do motor procedural de sprites (`sprite-gen`).

use sprite_gen::camera::{DIRS, PROP_ELEV_DEG, PROP_SPAN, PROP_YAW_DEG};
use sprite_gen::materials::CamoPalette;
use sprite_gen::models::artillery::{eval_artillery, ArtilleryParams};
use sprite_gen::models::mechanized::{eval_mechanized, MechanizedParams};
use sprite_gen::models::props::PROPS;
use sprite_gen::models::tank::{eval_tank, TankParams};
use sprite_gen::output::{compute_symmetric_crop_half, crop_and_resize};
use sprite_gen::shade::{render_model, RenderConfig, RenderedSprite};

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn mask_nonzero_pixels(sp: &RenderedSprite) -> usize {
    sp.mask.pixels().filter(|p| p.0[0] > 64).count()
}

fn opaque_bbox(sp: &RenderedSprite) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut any = false;
    for (x, y, px) in sp.rgba.enumerate_pixels() {
        if px.0[3] > 8 {
            any = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    any.then_some((min_x, min_y, max_x, max_y))
}

#[test]
fn determinismo_duas_execucoes_geram_mesmo_hash() {
    let cfg = RenderConfig::new(64, 2, 5.6, CamoPalette::Olive);
    let a = render_model(
        &|p, sc| eval_tank(p, sc, TankParams::reference()),
        45.0,
        cfg,
    );
    let b = render_model(
        &|p, sc| eval_tank(p, sc, TankParams::reference()),
        45.0,
        cfg,
    );
    assert_eq!(fnv1a_64(a.rgba.as_raw()), fnv1a_64(b.rgba.as_raw()));
    assert_eq!(fnv1a_64(a.mask.as_raw()), fnv1a_64(b.mask.as_raw()));
}

#[test]
fn oito_direcoes_mesmo_tamanho_pivo_e_mascara_nao_vazia() {
    let size = 64;
    let cfg = RenderConfig::new(size, 1, 5.6, CamoPalette::Olive);

    let tank_dirs: Vec<RenderedSprite> = DIRS
        .iter()
        .map(|&(_, yaw)| render_model(&|p, sc| eval_tank(p, sc, TankParams::medium()), yaw, cfg))
        .collect();
    let refs: Vec<&RenderedSprite> = tank_dirs.iter().collect();
    let half = compute_symmetric_crop_half(&refs, 0.06).expect("crop half válido");

    for (idx, sp) in tank_dirs.iter().enumerate() {
        let cropped = crop_and_resize(sp, half, size);
        assert_eq!(cropped.rgba.dimensions(), (size, size));
        assert_eq!(cropped.mask.dimensions(), (size, size));
        let (min_x, min_y, max_x, max_y) =
            opaque_bbox(&cropped).unwrap_or_else(|| panic!("direção {idx} vazia"));
        // O veículo deve ocupar área relevante após o recorte e ficar centrado em torno do pivô
        let cx = (min_x + max_x) as f32 * 0.5;
        let cy = (min_y + max_y) as f32 * 0.5;
        let center = size as f32 * 0.5;
        assert!(
            (cx - center).abs() < size as f32 * 0.25 && (cy - center).abs() < size as f32 * 0.25,
            "direção {idx} fora do pivô central: ({cx}, {cy}) vs {center}"
        );
        assert!(
            mask_nonzero_pixels(&cropped) > 0,
            "máscara de equipe vazia na direção {idx}"
        );
    }
}

#[test]
fn todos_veiculos_e_props_possuem_mascara_nao_vazia() {
    let cfg_v = RenderConfig::new(64, 1, 6.4, CamoPalette::Olive);
    let tank = render_model(
        &|p, sc| eval_tank(p, sc, TankParams::reference()),
        135.0,
        cfg_v,
    );
    let mech = render_model(
        &|p, sc| eval_mechanized(p, sc, MechanizedParams::reference()),
        135.0,
        cfg_v,
    );
    let arty = render_model(
        &|p, sc| eval_artillery(p, sc, ArtilleryParams::reference()),
        135.0,
        RenderConfig::new(64, 1, 7.2, CamoPalette::Olive),
    );
    assert!(mask_nonzero_pixels(&tank) > 0, "máscara vazia em tank");
    assert!(
        mask_nonzero_pixels(&mech) > 0,
        "máscara vazia em mechanized"
    );
    assert!(mask_nonzero_pixels(&arty) > 0, "máscara vazia em artillery");

    let cfg_p = RenderConfig::new(64, 1, PROP_SPAN, CamoPalette::Olive).with_elev(PROP_ELEV_DEG);
    for &(name, func) in &PROPS {
        let sp = render_model(&func, PROP_YAW_DEG, cfg_p);
        assert!(opaque_bbox(&sp).is_some(), "prop {name} vazio");
        assert!(
            mask_nonzero_pixels(&sp) > 0,
            "máscara de equipe vazia no prop {name}"
        );
    }
}

#[test]
fn parametrizacao_por_semente_e_deterministica_e_variada() {
    let a1 = TankParams::from_seed(42);
    let a2 = TankParams::from_seed(42);
    let b = TankParams::from_seed(99);
    assert_eq!(a1.hull_len, a2.hull_len);
    assert_eq!(a1.palette, a2.palette);
    assert_ne!(a1.hull_len, b.hull_len);

    let m1 = MechanizedParams::from_seed(7);
    let m2 = MechanizedParams::from_seed(7);
    assert_eq!(m1.axles, m2.axles);

    let r1 = ArtilleryParams::from_seed(13);
    let r2 = ArtilleryParams::from_seed(13);
    assert_eq!(r1.barrel_len, r2.barrel_len);
}
