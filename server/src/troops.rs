use base64::{engine::general_purpose::STANDARD, Engine};
use game_core::{GameConfig, UnitDefinition, UnitKind, UnitStats};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::RwLock,
};

pub const DIRECTIONS: [&str; 8] = [
    "norte", "nordeste", "leste", "sudeste", "sul", "sudoeste", "oeste", "noroeste",
];
pub const BASE_DIRECTIONS: [&str; 5] = ["norte", "nordeste", "leste", "sudeste", "sul"];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TroopManifest {
    pub id: String,
    pub name: String,
    pub category: String,
    #[serde(default = "default_scale_level")]
    pub scale_level: u8,
    pub images: BTreeMap<String, String>,
    #[serde(default)]
    pub transforms: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<UnitStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special_stats: Option<SpecialStats>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecialStats {
    pub speed_km_per_hour: u32,
    pub damage: i32,
    pub damage_radius_km: u32,
}

impl SpecialStats {
    pub fn apply(self, config: &mut GameConfig) {
        config.missile_speed_km_per_hour = self.speed_km_per_hour;
        config.missile_unit_damage = self.damage;
        config.missile_blast_radius_km = self.damage_radius_km;
    }
}

/// Item retornado por `GET /api/troops`, informando se há máscara de equipe disponível no disco.
#[derive(Clone, Debug, Serialize)]
pub struct TroopListItem {
    #[serde(flatten)]
    pub manifest: TroopManifest,
    pub has_mask: bool,
    pub image_revision: String,
}

#[derive(Deserialize)]
pub struct CreateTroop {
    pub name: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default = "default_scale_level")]
    pub scale_level: u8,
    pub images: BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct UpdateTroop {
    pub name: String,
    pub category: String,
    pub scale_level: Option<u8>,
    #[serde(default)]
    pub images: BTreeMap<String, String>,
}

fn default_category() -> String {
    "tank".into()
}

fn default_scale_level() -> u8 {
    3
}

fn validate_scale_level(level: u8) -> Result<u8, String> {
    if (1..=10).contains(&level) {
        Ok(level)
    } else {
        Err("o nível de escala deve estar entre 1 e 10".into())
    }
}

/// Variante de imagem pedida pelo cliente (tamanho reduzido e/ou máscara de equipe).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageVariant {
    pub small: bool,
    pub mask: bool,
}

/// Caminhos relativos a tentar, em ordem de preferência, para a variante pedida.
fn variant_paths(relative: &str, variant: ImageVariant) -> Vec<String> {
    let (dir, file) = match relative.rfind('/') {
        Some(i) => (&relative[..=i], &relative[i + 1..]),
        None => ("", relative),
    };
    let file = if variant.mask {
        match file.rfind('.') {
            Some(i) => format!("{}_mask{}", &file[..i], &file[i..]),
            None => return Vec::new(),
        }
    } else {
        file.to_string()
    };
    let full = format!("{dir}{file}");
    if variant.small {
        vec![format!("{dir}128/{file}"), full]
    } else {
        vec![full]
    }
}

pub struct TroopStore {
    root: PathBuf,
    entries: RwLock<Vec<TroopManifest>>,
}

impl TroopStore {
    pub fn load(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root = root.into();
        fs::create_dir_all(&root).map_err(|e| format!("não foi possível criar troops: {e}"))?;
        let registry = root.join("registry.json");
        let entries = if registry.exists() {
            serde_json::from_str(&fs::read_to_string(&registry).map_err(|e| e.to_string())?)
                .map_err(|e| format!("registry.json inválido: {e}"))?
        } else {
            Vec::new()
        };
        Ok(Self {
            root,
            entries: RwLock::new(entries),
        })
    }

    fn troop_has_mask(&self, troop: &TroopManifest) -> bool {
        let mask_variant = ImageVariant {
            small: false,
            mask: true,
        };
        troop.images.values().any(|relative| {
            variant_paths(relative, mask_variant)
                .into_iter()
                .any(|cand| safe_join(&self.root, &cand).is_ok_and(|p| p.exists()))
        })
    }

    fn image_revision(&self, troop: &TroopManifest) -> String {
        troop
            .images
            .values()
            .filter_map(|relative| safe_join(&self.root, relative).ok())
            .filter_map(|path| path.metadata().ok()?.modified().ok())
            .filter_map(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
            .max()
            .unwrap_or_default()
            .as_nanos()
            .to_string()
    }

    pub fn list(&self) -> Vec<TroopListItem> {
        self.entries
            .read()
            .expect("troop registry lock")
            .iter()
            .map(|manifest| TroopListItem {
                has_mask: self.troop_has_mask(manifest),
                image_revision: self.image_revision(manifest),
                manifest: manifest.clone(),
            })
            .collect()
    }

    pub fn definitions(&self, config: &GameConfig) -> BTreeMap<String, UnitDefinition> {
        self.entries
            .read()
            .expect("troop registry lock")
            .iter()
            .filter_map(|troop| {
                let kind = category_kind(&troop.category)?;
                Some((
                    troop.id.clone(),
                    UnitDefinition {
                        id: troop.id.clone(),
                        name: troop.name.clone(),
                        kind,
                        stats: troop
                            .stats
                            .clone()
                            .unwrap_or_else(|| config.unit(kind).clone()),
                    },
                ))
            })
            .collect()
    }

    pub fn apply_missile_model(&self, config: &mut GameConfig) {
        let Some(id) = config.missile_sprite_id.as_deref() else {
            return;
        };
        let Ok(entries) = self.entries.read() else {
            return;
        };
        if let Some(stats) = entries
            .iter()
            .find(|entry| entry.id == id && entry.category == "special")
            .and_then(|entry| entry.special_stats)
        {
            stats.apply(config);
        }
    }

    pub fn update_special_stats(
        &self,
        id: &str,
        stats: SpecialStats,
    ) -> Result<TroopManifest, String> {
        if stats.speed_km_per_hour == 0 || stats.damage < 0 {
            return Err("Informe velocidade maior que zero e dano não negativo.".into());
        }
        let mut entries = self.entries.write().map_err(|_| "registro indisponível")?;
        let mut updated = entries.clone();
        let troop = updated
            .iter_mut()
            .find(|entry| entry.id == id && entry.category == "special")
            .ok_or("objeto especial não encontrado")?;
        troop.special_stats = Some(stats);
        let result = troop.clone();
        let json = serde_json::to_string_pretty(&updated).map_err(|error| error.to_string())?;
        fs::write(self.root.join("registry.json"), format!("{json}\n"))
            .map_err(|error| format!("falha ao salvar registro: {error}"))?;
        *entries = updated;
        Ok(result)
    }

    pub fn update_stats(&self, id: &str, mut stats: UnitStats) -> Result<TroopManifest, String> {
        let mut entries = self.entries.write().map_err(|_| "registro indisponível")?;
        let troop = entries
            .iter_mut()
            .find(|troop| troop.id == id)
            .ok_or("tropa não encontrada")?;
        let kind = category_kind(&troop.category).ok_or("o item é um recurso visual")?;
        if kind != UnitKind::Aircraft {
            stats.flight_range_km = 0;
            stats.low_flight = false;
        }
        troop.stats = Some(stats);
        let result = troop.clone();
        let json = serde_json::to_string_pretty(&*entries).map_err(|e| e.to_string())?;
        fs::write(self.root.join("registry.json"), format!("{json}\n"))
            .map_err(|e| format!("falha ao salvar registro: {e}"))?;
        Ok(result)
    }

    /// Lê a imagem de uma direção. `variant` escolhe a versão reduzida (`128/`) e/ou a
    /// máscara de equipe (`*_mask.png`) gravadas pelo sprite-gen ao lado da imagem registrada.
    /// Sem versão reduzida no disco, devolve a imagem em tamanho cheio; máscara ausente é erro.
    pub fn image(
        &self,
        id: &str,
        direction: &str,
        variant: ImageVariant,
    ) -> Result<(Vec<u8>, &'static str), String> {
        if !DIRECTIONS.contains(&direction) {
            return Err("direção inválida".into());
        }
        let relative = {
            let entries = self.entries.read().map_err(|_| "registro indisponível")?;
            let troop = entries
                .iter()
                .find(|t| t.id == id)
                .ok_or("tropa não encontrada")?;
            troop
                .images
                .get(direction)
                .ok_or("imagem não encontrada")?
                .clone()
        };
        let candidates = variant_paths(&relative, variant);
        for rel in candidates {
            let path = safe_join(&self.root, &rel)?;
            let mime = mime_for_path(&path).ok_or("formato de imagem inválido")?;
            if let Ok(bytes) = fs::read(&path) {
                return Ok((bytes, mime));
            }
        }
        Err("imagem não encontrada".into())
    }

    pub fn create(&self, req: CreateTroop) -> Result<TroopManifest, String> {
        let name = req.name.trim();
        if name.len() < 2 || name.len() > 60 {
            return Err("o nome deve ter entre 2 e 60 caracteres".into());
        }
        if req.images.len() != BASE_DIRECTIONS.len()
            || BASE_DIRECTIONS.iter().any(|d| !req.images.contains_key(*d))
        {
            return Err(
                "envie exatamente as cinco imagens-base: norte, nordeste, leste, sudeste e sul"
                    .into(),
            );
        }
        let id = slug(name);
        if id.len() < 2 {
            return Err("o nome precisa gerar um identificador válido".into());
        }
        let category = slug(&req.category);
        if category.is_empty() {
            return Err("categoria inválida".into());
        }
        let scale_level = validate_scale_level(req.scale_level)?;

        let mut entries = self.entries.write().map_err(|_| "registro indisponível")?;
        if entries.iter().any(|t| t.id == id) {
            return Err("já existe uma tropa com esse nome".into());
        }
        let dir = self.root.join("custom").join(&id);
        if dir.exists() {
            return Err("a pasta dessa tropa já existe".into());
        }
        fs::create_dir_all(&dir).map_err(|e| format!("falha ao criar pasta: {e}"))?;

        let mut paths = BTreeMap::new();
        for direction in BASE_DIRECTIONS {
            let data_url = req.images.get(direction).expect("direção validada");
            let (extension, bytes) = decode_image(data_url)?;
            if bytes.len() > 5 * 1024 * 1024 {
                return Err(format!("{direction}: imagem excede 5 MB"));
            }
            let relative = format!("custom/{id}/{direction}.{extension}");
            fs::write(self.root.join(&relative), bytes)
                .map_err(|e| format!("falha ao salvar {direction}: {e}"))?;
            paths.insert(direction.to_string(), relative);
        }
        let mut transforms = BTreeMap::new();
        for (direction, source, transform) in mirrored_directions() {
            paths.insert(
                direction.to_string(),
                paths.get(source).expect("imagem-base validada").clone(),
            );
            transforms.insert(direction.to_string(), transform.to_string());
        }
        let manifest = TroopManifest {
            id,
            name: name.to_string(),
            category,
            scale_level,
            images: paths,
            transforms,
            stats: None,
            special_stats: None,
        };
        entries.push(manifest.clone());
        entries.sort_by_key(|a| a.name.to_lowercase());
        let json = serde_json::to_string_pretty(&*entries).map_err(|e| e.to_string())?;
        fs::write(self.root.join("registry.json"), format!("{json}\n"))
            .map_err(|e| format!("falha ao salvar registro: {e}"))?;
        Ok(manifest)
    }

    pub fn update(&self, id: &str, req: UpdateTroop) -> Result<TroopManifest, String> {
        let name = req.name.trim();
        if name.len() < 2 || name.len() > 60 {
            return Err("o nome deve ter entre 2 e 60 caracteres".into());
        }
        if req
            .images
            .keys()
            .any(|direction| !BASE_DIRECTIONS.contains(&direction.as_str()))
        {
            return Err("só é possível substituir as cinco imagens-base".into());
        }
        let category = slug(&req.category);
        if category.is_empty() {
            return Err("categoria inválida".into());
        }
        let scale_level = req.scale_level.map(validate_scale_level).transpose()?;

        let mut entries = self.entries.write().map_err(|_| "registro indisponível")?;
        let index = entries
            .iter()
            .position(|troop| troop.id == id)
            .ok_or("tropa não encontrada")?;
        if entries
            .iter()
            .enumerate()
            .any(|(i, troop)| i != index && troop.name.eq_ignore_ascii_case(name))
        {
            return Err("já existe uma tropa com esse nome".into());
        }

        let mut troop = entries[index].clone();
        let dir = self.root.join("custom").join(id);
        fs::create_dir_all(&dir).map_err(|e| format!("falha ao criar pasta: {e}"))?;
        for (direction, data_url) in req.images {
            let (extension, bytes) = decode_image(&data_url)?;
            if bytes.len() > 5 * 1024 * 1024 {
                return Err(format!("{direction}: imagem excede 5 MB"));
            }
            let relative = format!("custom/{id}/{direction}.{extension}");
            fs::write(self.root.join(&relative), bytes)
                .map_err(|e| format!("falha ao salvar {direction}: {e}"))?;
            troop.images.insert(direction, relative);
        }
        for (direction, source, transform) in mirrored_directions() {
            troop.images.insert(
                direction.to_string(),
                troop
                    .images
                    .get(source)
                    .ok_or("registro sem uma imagem-base obrigatória")?
                    .clone(),
            );
            troop
                .transforms
                .insert(direction.to_string(), transform.to_string());
        }
        troop.name = name.to_string();
        troop.category = category;
        if let Some(level) = scale_level {
            troop.scale_level = level;
        }
        entries[index] = troop.clone();
        entries.sort_by_key(|a| a.name.to_lowercase());
        let json = serde_json::to_string_pretty(&*entries).map_err(|e| e.to_string())?;
        fs::write(self.root.join("registry.json"), format!("{json}\n"))
            .map_err(|e| format!("falha ao salvar registro: {e}"))?;
        Ok(troop)
    }
}

pub fn category_kind(category: &str) -> Option<UnitKind> {
    match category {
        "infantry" => Some(UnitKind::Infantry),
        "mechanized" => Some(UnitKind::Mechanized),
        "tank" => Some(UnitKind::Tank),
        "artillery" => Some(UnitKind::Artillery),
        "antiair" => Some(UnitKind::AntiAir),
        "aircraft" => Some(UnitKind::Aircraft),
        "navy" => Some(UnitKind::Navy),
        _ => None,
    }
}

/// Configuração com o catálogo real de `troops/` aplicado, como o servidor faz ao iniciar.
pub fn with_troop_catalog(
    mut config: GameConfig,
    root: impl Into<PathBuf>,
) -> Result<GameConfig, String> {
    let store = TroopStore::load(root)?;
    config.unit_definitions = store.definitions(&config);
    store.apply_missile_model(&mut config);
    Ok(config)
}

fn mirrored_directions() -> [(&'static str, &'static str, &'static str); 3] {
    [
        ("noroeste", "nordeste", "scaleX(-1)"),
        ("oeste", "leste", "scaleX(-1)"),
        ("sudoeste", "sudeste", "scaleX(-1)"),
    ]
}

fn safe_join(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let rel = Path::new(relative);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("caminho de imagem inválido".into());
    }
    Ok(root.join(rel))
}

fn decode_image(value: &str) -> Result<(&'static str, Vec<u8>), String> {
    let (prefix, encoded) = value
        .split_once(',')
        .ok_or("imagem deve ser enviada como data URL")?;
    let extension = match prefix {
        "data:image/png;base64" => "png",
        "data:image/jpeg;base64" => "jpg",
        "data:image/webp;base64" => "webp",
        _ => return Err("use imagens PNG, JPEG ou WebP".into()),
    };
    STANDARD
        .decode(encoded)
        .map(|b| (extension, b))
        .map_err(|_| "imagem base64 inválida".into())
}

fn mime_for_path(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn slug(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slug_estavel() {
        assert_eq!(slug("Leopard 2A4"), "leopard-2a4");
    }
    #[test]
    fn bloqueia_traversal() {
        assert!(safe_join(Path::new("troops"), "../senha").is_err());
    }
    #[test]
    fn variante_reduzida_tenta_128_antes_do_tamanho_cheio() {
        let v = ImageVariant {
            small: true,
            mask: false,
        };
        assert_eq!(
            variant_paths("procedural/t/norte.png", v),
            vec!["procedural/t/128/norte.png", "procedural/t/norte.png"]
        );
    }
    #[test]
    fn variante_mascara_usa_sufixo_mask() {
        let v = ImageVariant {
            small: true,
            mask: true,
        };
        assert_eq!(
            variant_paths("procedural/t/sul.png", v),
            vec!["procedural/t/128/sul_mask.png", "procedural/t/sul_mask.png"]
        );
        let full = ImageVariant {
            small: false,
            mask: true,
        };
        assert_eq!(variant_paths("a.png", full), vec!["a_mask.png"]);
        assert!(variant_paths("semext", full).is_empty());
    }
    #[test]
    fn cinco_bases_cobrem_oito_direcoes() {
        assert_eq!(BASE_DIRECTIONS.len(), 5);
        assert_eq!(DIRECTIONS.len(), 8);
    }
    #[test]
    fn escala_aceita_apenas_niveis_de_um_a_dez() {
        assert_eq!(validate_scale_level(1).unwrap(), 1);
        assert_eq!(validate_scale_level(10).unwrap(), 10);
        assert!(validate_scale_level(0).is_err());
        assert!(validate_scale_level(11).is_err());
    }
    #[test]
    fn list_informa_has_mask_conforme_arquivos_no_disco() {
        let dir = std::env::temp_dir().join(format!("gw_troops_mask_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("com")).unwrap();
        fs::create_dir_all(dir.join("sem")).unwrap();
        fs::write(dir.join("com/leste.png"), b"png").unwrap();
        fs::write(dir.join("com/leste_mask.png"), b"png").unwrap();
        fs::write(dir.join("sem/leste.png"), b"png").unwrap();

        let manifests = vec![
            TroopManifest {
                id: "com-mask".into(),
                name: "Com Mask".into(),
                category: "tank".into(),
                scale_level: 3,
                images: BTreeMap::from([("leste".into(), "com/leste.png".into())]),
                transforms: BTreeMap::new(),
                stats: None,
                special_stats: None,
            },
            TroopManifest {
                id: "sem-mask".into(),
                name: "Sem Mask".into(),
                category: "infantry".into(),
                scale_level: 3,
                images: BTreeMap::from([("leste".into(), "sem/leste.png".into())]),
                transforms: BTreeMap::new(),
                stats: None,
                special_stats: None,
            },
        ];
        fs::write(
            dir.join("registry.json"),
            serde_json::to_string(&manifests).unwrap(),
        )
        .unwrap();

        let store = TroopStore::load(&dir).unwrap();
        let items = store.list();
        assert_eq!(items.len(), 2);
        assert!(
            items
                .iter()
                .find(|i| i.manifest.id == "com-mask")
                .unwrap()
                .has_mask
        );
        assert!(
            !items
                .iter()
                .find(|i| i.manifest.id == "sem-mask")
                .unwrap()
                .has_mask
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
