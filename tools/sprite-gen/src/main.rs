//! CLI do motor procedural de sprites SDF (`sprite-gen`).
//!
//! Exemplos:
//!   cargo run -p sprite-gen --release -- --all
//!   cargo run -p sprite-gen --release -- --only tank --size 256 --out troops/procedural --registry

use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;
use sprite_gen::camera::{DIRS, PROP_ELEV_DEG, PROP_SPAN, PROP_YAW_DEG};
use sprite_gen::materials::CamoPalette;
use sprite_gen::models::artillery::{eval_artillery, ArtilleryParams};
use sprite_gen::models::mechanized::{eval_mechanized, MechanizedParams};
use sprite_gen::models::props::PROPS;
use sprite_gen::models::tank::{eval_tank, TankParams};
use sprite_gen::output::{
    build_procedural_entry, compute_symmetric_crop_half, crop_and_resize, downscale_sprite,
    save_sprite_pair, upsert_registry, RegistryEntry,
};
use sprite_gen::sdf::Scene;
use sprite_gen::shade::{render_model, RenderConfig, RenderedSprite};
use sprite_gen::vec3::Vec3;

#[derive(Parser, Debug)]
#[command(
    name = "sprite-gen",
    about = "Gera sprites procedurais determinísticos (veículos em 8 direções e construções) via SDF ray marching"
)]
struct Cli {
    /// Gera todos os modelos padrão (veículos + construções)
    #[arg(long)]
    all: bool,

    /// Gera apenas um modelo específico (ex.: tank, mechanized, artillery, barracks, factory, airbase, port, depot, fortification, radar)
    #[arg(long)]
    only: Option<String>,

    /// Gera também variantes leve/médio/pesado com sementes fixas para veículos
    #[arg(long)]
    variants: bool,

    /// Resolução principal em pixels (gera também versão 128 px quando size >= 256)
    #[arg(long, default_value_t = 256)]
    size: u32,

    /// Fator de supersampling (padrão 3x)
    #[arg(long, default_value_t = 3)]
    ss: u32,

    /// Diretório de saída para veículos procedurais
    #[arg(long, default_value = "troops/procedural")]
    out: PathBuf,

    /// Diretório de saída para construções (props)
    #[arg(long, default_value = "client/assets/props")]
    props_out: PathBuf,

    /// Atualiza `troops/registry.json` com os veículos procedurais gerados
    #[arg(long)]
    registry: bool,

    /// Caminho do arquivo de registro de tropas
    #[arg(long, default_value = "troops/registry.json")]
    registry_path: PathBuf,

    /// Mantém o visual antigo de maquete nas construções (padrão: visão de satélite 90°)
    #[arg(long)]
    classic_props: bool,

    /// Desativa recorte automático de margem (útil para comparação 1:1 com protótipo)
    #[arg(long)]
    no_crop: bool,
}

struct VehicleSpec {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    scale_level: u8,
    span: f32,
    palette: CamoPalette,
    kind: VehicleKind,
}

enum VehicleKind {
    Tank(TankParams),
    Mechanized(MechanizedParams),
    Artillery(ArtilleryParams),
}

impl VehicleKind {
    fn eval(&self, p: Vec3, sc: &mut Scene) {
        match *self {
            Self::Tank(cfg) => eval_tank(p, sc, cfg),
            Self::Mechanized(cfg) => eval_mechanized(p, sc, cfg),
            Self::Artillery(cfg) => eval_artillery(p, sc, cfg),
        }
    }
}

fn vehicle_specs(include_variants: bool) -> Vec<VehicleSpec> {
    let mut specs = vec![
        VehicleSpec {
            id: "proc-tank-medio",
            name: "Carro de Combate Médio",
            category: "tank",
            scale_level: 3,
            span: 5.6,
            palette: CamoPalette::Olive,
            kind: VehicleKind::Tank(TankParams::medium()),
        },
        VehicleSpec {
            id: "proc-blindado-8x8",
            name: "Blindado 8x8",
            category: "mechanized",
            scale_level: 3,
            span: 5.6,
            palette: CamoPalette::Olive,
            kind: VehicleKind::Mechanized(MechanizedParams::medium()),
        },
        VehicleSpec {
            id: "proc-obus-autopropulsado",
            name: "Obus Autopropulsado",
            category: "artillery",
            scale_level: 3,
            span: 7.2,
            palette: CamoPalette::Olive,
            kind: VehicleKind::Artillery(ArtilleryParams::medium()),
        },
    ];

    if include_variants {
        specs.extend([
            VehicleSpec {
                id: "proc-tank-leve",
                name: "Carro de Combate Leve",
                category: "tank",
                scale_level: 2,
                span: 5.6,
                palette: CamoPalette::Olive,
                kind: VehicleKind::Tank(TankParams::light()),
            },
            VehicleSpec {
                id: "proc-tank-pesado",
                name: "Carro de Combate Pesado",
                category: "tank",
                scale_level: 4,
                span: 5.8,
                palette: CamoPalette::Olive,
                kind: VehicleKind::Tank(TankParams::heavy()),
            },
            VehicleSpec {
                id: "proc-blindado-6x6",
                name: "Blindado Leve 6x6",
                category: "mechanized",
                scale_level: 2,
                span: 5.6,
                palette: CamoPalette::Olive,
                kind: VehicleKind::Mechanized(MechanizedParams::light()),
            },
            VehicleSpec {
                id: "proc-obus-pesado",
                name: "Obus Pesado Autopropulsado",
                category: "artillery",
                scale_level: 4,
                span: 7.6,
                palette: CamoPalette::Olive,
                kind: VehicleKind::Artillery(ArtilleryParams::heavy()),
            },
        ]);
    }
    specs
}

fn matches_filter(only: Option<&str>, id: &str, category: &str) -> bool {
    match only {
        None => true,
        Some(f) => f == id || f == category,
    }
}

/// Elevação da câmera para veículos (mais alta que a dos props, como nos sprites de `troops/`).
const VEHICLE_ELEV_DEG: f32 = 40.0;
/// Resolução da pré-renderização usada só para medir o contorno.
const FIT_PREVIEW_SIZE: u32 = 96;
/// Margem relativa em volta do maior contorno.
const FIT_MARGIN: f32 = 0.04;

/// Mede o contorno das 8 direções numa prévia barata e devolve o vão que o enquadra.
fn fit_span(spec: &VehicleSpec, cfg: RenderConfig) -> f32 {
    let preview = RenderConfig {
        size: FIT_PREVIEW_SIZE,
        ss: 1,
        ..cfg
    };
    let sprites: Vec<RenderedSprite> = DIRS
        .iter()
        .map(|&(_, yaw)| render_model(&|p, sc| spec.kind.eval(p, sc), yaw, preview))
        .collect();
    let refs: Vec<&RenderedSprite> = sprites.iter().collect();
    match compute_symmetric_crop_half(&refs, FIT_MARGIN) {
        Some(half) => cfg.span * (half as f32 + 1.0) / (FIT_PREVIEW_SIZE as f32 * 0.5),
        None => cfg.span,
    }
}

fn main() {
    let cli = Cli::parse();
    if !cli.all && cli.only.is_none() {
        eprintln!("Informe --all ou --only <modelo>. Use --help para opções.");
        std::process::exit(2);
    }

    let t0 = Instant::now();
    let mut generated = 0usize;
    let mut reg_entries: Vec<RegistryEntry> = Vec::new();
    let emit_128 = cli.size >= 256;

    // 1) Veículos em 8 direções reais com recorte unificado (mesmo pivô e escala)
    for spec in vehicle_specs(cli.variants) {
        if !matches_filter(cli.only.as_deref(), spec.id, spec.category) {
            continue;
        }
        let base_cfg = RenderConfig::new(cli.size, cli.ss, spec.span, spec.palette)
            .with_elev(VEHICLE_ELEV_DEG);
        // Enquadramento: ajusta o vão da câmera ao maior contorno das 8 direções e renderiza
        // já na resolução final (sem reamostrar e borrar como o recorte + resize fazia).
        let cfg = if cli.no_crop {
            base_cfg
        } else {
            base_cfg.with_span(fit_span(&spec, base_cfg))
        };
        let raw_dirs: Vec<(&str, RenderedSprite)> = DIRS
            .iter()
            .map(|&(dname, yaw)| {
                let sp = render_model(&|p, sc| spec.kind.eval(p, sc), yaw, cfg);
                (dname, sp)
            })
            .collect();

        let dir_256 = cli.out.join(spec.id);
        let dir_128 = cli.out.join(spec.id).join("128");
        for (dname, final_sp) in &raw_dirs {
            save_sprite_pair(
                &final_sp.rgba,
                &final_sp.mask,
                &dir_256.join(format!("{dname}.png")),
                &dir_256.join(format!("{dname}_mask.png")),
            )
            .expect("falha ao salvar sprite de veículo");

            if emit_128 {
                let small = downscale_sprite(final_sp, 128);
                save_sprite_pair(
                    &small.rgba,
                    &small.mask,
                    &dir_128.join(format!("{dname}.png")),
                    &dir_128.join(format!("{dname}_mask.png")),
                )
                .expect("falha ao salvar sprite 128 px");
            }
            generated += 1;
        }

        reg_entries.push(build_procedural_entry(
            spec.id,
            spec.name,
            spec.category,
            spec.scale_level,
            "procedural",
        ));
    }

    // 2) Construções (props)
    for &(name, func) in &PROPS {
        if let Some(f) = cli.only.as_deref() {
            if f != name && f != "props" {
                continue;
            }
        }
        let cfg = RenderConfig::new(cli.size, cli.ss, PROP_SPAN, CamoPalette::Olive)
            .with_elev(PROP_ELEV_DEG)
            .with_satellite(!cli.classic_props);
        let raw = render_model(&func, PROP_YAW_DEG, cfg);
        let final_sp = if cli.no_crop {
            raw
        } else if let Some(h) = compute_symmetric_crop_half(&[&raw], 0.06) {
            crop_and_resize(&raw, h, cli.size)
        } else {
            raw
        };

        save_sprite_pair(
            &final_sp.rgba,
            &final_sp.mask,
            &cli.props_out.join(format!("{name}.png")),
            &cli.props_out.join(format!("{name}_mask.png")),
        )
        .expect("falha ao salvar prop");

        if emit_128 {
            let small = downscale_sprite(&final_sp, 128);
            let p128 = cli.props_out.join("128");
            save_sprite_pair(
                &small.rgba,
                &small.mask,
                &p128.join(format!("{name}.png")),
                &p128.join(format!("{name}_mask.png")),
            )
            .expect("falha ao salvar prop 128 px");
        }
        generated += 1;
    }

    if cli.registry && !reg_entries.is_empty() {
        upsert_registry(&cli.registry_path, &reg_entries)
            .expect("falha ao atualizar troops/registry.json");
        println!(
            "Registro atualizado em {} ({} veículos procedurais)",
            cli.registry_path.display(),
            reg_entries.len()
        );
    }

    println!(
        "{generated} sprites gerados em {:.2}s -> {} / {}",
        t0.elapsed().as_secs_f32(),
        cli.out.display(),
        cli.props_out.display()
    );
}
