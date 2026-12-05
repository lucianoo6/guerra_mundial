//! Recorte consistente com pivô fixo, exportação PNG (256/128 px) e registro em `troops/registry.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use image::imageops::{crop_imm, resize, FilterType};
use image::{GrayImage, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::camera::DIRS;
use crate::shade::RenderedSprite;

/// Calcula o raio máximo simétrico em torno do centro `(w/2, h/2)` cobrindo todos os sprites
/// fornecidos (todas as 8 direções de um mesmo veículo), preservando escala e pivô fixo.
pub fn compute_symmetric_crop_half(sprites: &[&RenderedSprite], margin_ratio: f32) -> Option<u32> {
    let first = sprites.first()?;
    let (w, h) = first.rgba.dimensions();
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let mut max_dist = 0.0f32;

    for sp in sprites {
        for (x, y, px) in sp.rgba.enumerate_pixels() {
            if px.0[3] > 4 {
                let dx = (x as f32 + 0.5 - cx).abs();
                let dy = (y as f32 + 0.5 - cy).abs();
                max_dist = max_dist.max(dx).max(dy);
            }
        }
    }

    if max_dist <= 1.0 {
        return None;
    }

    let padded = (max_dist * (1.0 + margin_ratio)).ceil() as u32;
    let max_half = w.min(h) / 2;
    Some(padded.clamp(8, max_half))
}

/// Recorta um sprite simetricamente ao redor do centro e redimensiona para `target_size x target_size`.
pub fn crop_and_resize(sprite: &RenderedSprite, half: u32, target_size: u32) -> RenderedSprite {
    let (w, h) = sprite.rgba.dimensions();
    let cx = w / 2;
    let cy = h / 2;
    let half = half.min(cx).min(cy).max(1);
    let side = half * 2;
    let x0 = cx - half;
    let y0 = cy - half;

    let sub_rgba = crop_imm(&sprite.rgba, x0, y0, side, side).to_image();
    let sub_mask = crop_imm(&sprite.mask, x0, y0, side, side).to_image();

    if side == target_size {
        RenderedSprite {
            rgba: sub_rgba,
            mask: sub_mask,
        }
    } else {
        RenderedSprite {
            rgba: resize(&sub_rgba, target_size, target_size, FilterType::Lanczos3),
            mask: resize(&sub_mask, target_size, target_size, FilterType::Triangle),
        }
    }
}

/// Redimensiona um sprite já recortado para uma resolução secundária (ex.: 128 px).
pub fn downscale_sprite(sprite: &RenderedSprite, target_size: u32) -> RenderedSprite {
    RenderedSprite {
        rgba: resize(&sprite.rgba, target_size, target_size, FilterType::Lanczos3),
        mask: resize(&sprite.mask, target_size, target_size, FilterType::Triangle),
    }
}

/// Salva RGBA e máscara L8 em disco (determinístico: sem metadados variáveis).
pub fn save_sprite_pair(
    rgba: &RgbaImage,
    mask: &GrayImage,
    rgba_path: &Path,
    mask_path: &Path,
) -> Result<(), String> {
    if let Some(parent) = rgba_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("falha ao criar diretório: {e}"))?;
    }
    rgba.save(rgba_path)
        .map_err(|e| format!("falha ao salvar {}: {e}", rgba_path.display()))?;
    mask.save(mask_path)
        .map_err(|e| format!("falha ao salvar {}: {e}", mask_path.display()))?;
    Ok(())
}

/// Entrada compatível com `troops/registry.json` (sem `transforms`, pois as 8 direções são reais).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegistryEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub scale_level: u8,
    pub images: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub transforms: BTreeMap<String, String>,
}

pub fn build_procedural_entry(
    id: &str,
    name: &str,
    category: &str,
    scale_level: u8,
    rel_prefix: &str,
) -> RegistryEntry {
    let mut images = BTreeMap::new();
    for (dir_name, _) in DIRS {
        images.insert(
            dir_name.to_string(),
            format!("{rel_prefix}/{id}/{dir_name}.png"),
        );
    }
    RegistryEntry {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        scale_level,
        images,
        transforms: BTreeMap::new(),
    }
}

/// Atualiza `troops/registry.json` inserindo ou substituindo as entradas procedurais pelo `id`.
pub fn upsert_registry(registry_path: &Path, new_entries: &[RegistryEntry]) -> Result<(), String> {
    let mut existing: Vec<RegistryEntry> = if registry_path.exists() {
        let raw = fs::read_to_string(registry_path)
            .map_err(|e| format!("falha ao ler {}: {e}", registry_path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("JSON inválido em {}: {e}", registry_path.display()))?
    } else {
        Vec::new()
    };

    for entry in new_entries {
        if let Some(slot) = existing.iter_mut().find(|e| e.id == entry.id) {
            *slot = entry.clone();
        } else {
            existing.push(entry.clone());
        }
    }
    existing.sort_by(|a, b| a.id.cmp(&b.id));

    let json = serde_json::to_string_pretty(&existing)
        .map_err(|e| format!("falha ao serializar registry.json: {e}"))?;
    if let Some(parent) = registry_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("falha ao criar diretório: {e}"))?;
    }
    fs::write(registry_path, format!("{json}\n"))
        .map_err(|e| format!("falha ao gravar {}: {e}", registry_path.display()))?;
    Ok(())
}
