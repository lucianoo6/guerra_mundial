//! Materiais e paletas de camuflagem para o renderizador SDF.
//!
//! Os albedos estão em espaço linear (a saída aplica gama 2.2), calibrados para o oliva
//! quente e saturado dos sprites de referência em `troops/`.

use crate::vec3::Vec3;

pub const MAT_HULL: u8 = 0;
pub const MAT_TRACK: u8 = 1;
pub const MAT_METAL: u8 = 2;
pub const MAT_TEAM: u8 = 3;
pub const MAT_OPTICS: u8 = 4;
pub const MAT_STOWAGE: u8 = 5;
pub const MAT_CONCRETE: u8 = 6;
pub const MAT_ROOF: u8 = 7;
/// Borracha de pneus e aros das rodas de apoio.
pub const MAT_RUBBER: u8 = 8;
/// Lente de farol (clara, alto brilho).
pub const MAT_LAMP: u8 = 9;
/// Lanterna traseira / refletor vermelho.
pub const MAT_LAMP_RED: u8 = 10;
/// Aço sem pintura (anéis, cubos, garras desgastadas).
pub const MAT_STEEL: u8 = 11;
/// Grade/tela escura de motor e exaustão.
pub const MAT_GRILLE: u8 = 12;

#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub base: Vec3,
    /// Intensidade especular.
    pub spec: f32,
    /// Expoente de brilho (Blinn-Phong).
    pub gloss: f32,
    pub is_team: bool,
    /// Quanto as arestas convexas clareiam (tinta lascada / metal polido).
    pub wear: f32,
    /// Afinidade com a poeira que se acumula na parte baixa do veículo.
    pub dust: f32,
    /// Material sem painéis de chapa (não recebe manchas de sujeira por ruído).
    pub plain: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CamoPalette {
    Olive,
    Desert,
    Urban,
    Arctic,
}

impl CamoPalette {
    pub fn from_seed_index(v: u32) -> Self {
        match v % 4 {
            0 => Self::Olive,
            1 => Self::Desert,
            2 => Self::Urban,
            _ => Self::Arctic,
        }
    }

    pub fn hull_color(self) -> Vec3 {
        match self {
            Self::Olive => Vec3::new(0.088, 0.078, 0.036),
            Self::Desert => Vec3::new(0.40, 0.30, 0.15),
            Self::Urban => Vec3::new(0.15, 0.16, 0.16),
            Self::Arctic => Vec3::new(0.52, 0.54, 0.55),
        }
    }

    pub fn metal_color(self) -> Vec3 {
        match self {
            Self::Olive => Vec3::new(0.060, 0.056, 0.028),
            Self::Desert => Vec3::new(0.27, 0.21, 0.11),
            Self::Urban => Vec3::new(0.10, 0.11, 0.11),
            Self::Arctic => Vec3::new(0.36, 0.38, 0.40),
        }
    }

    /// Lona/equipamento: tom levemente mais marrom que o casco.
    pub fn stowage_color(self) -> Vec3 {
        match self {
            Self::Olive => Vec3::new(0.085, 0.068, 0.036),
            Self::Desert => Vec3::new(0.34, 0.27, 0.15),
            Self::Urban => Vec3::new(0.13, 0.12, 0.10),
            Self::Arctic => Vec3::new(0.42, 0.42, 0.40),
        }
    }
}

/// Cor da poeira aplicada sobre esteiras, rodas e partes baixas.
pub const DUST_COLOR: Vec3 = Vec3::new(0.17, 0.14, 0.09);

const fn mat(base: Vec3, spec: f32, gloss: f32, wear: f32, dust: f32) -> Material {
    Material {
        base,
        spec,
        gloss,
        is_team: false,
        wear,
        dust,
        plain: false,
    }
}

pub fn material_for(id: u8, palette: CamoPalette) -> Material {
    match id {
        MAT_TRACK => Material {
            plain: true,
            ..mat(Vec3::new(0.035, 0.033, 0.030), 0.35, 24.0, 0.9, 0.45)
        },
        MAT_METAL => mat(palette.metal_color(), 0.28, 30.0, 0.55, 0.6),
        MAT_TEAM => Material {
            is_team: true,
            // Painel tingível: tom de casco clareado, sem cara de "adesivo" branco.
            ..mat(
                palette.hull_color() * 0.85 + Vec3::new(0.03, 0.03, 0.026),
                0.18,
                26.0,
                0.4,
                0.5,
            )
        },
        MAT_OPTICS => Material {
            plain: true,
            ..mat(Vec3::new(0.012, 0.022, 0.030), 1.30, 90.0, 0.0, 0.0)
        },
        MAT_STOWAGE => mat(palette.stowage_color(), 0.06, 10.0, 0.15, 0.7),
        MAT_CONCRETE => mat(Vec3::new(0.40, 0.38, 0.33), 0.08, 12.0, 0.25, 0.3),
        MAT_ROOF => mat(Vec3::new(0.24, 0.10, 0.07), 0.08, 12.0, 0.2, 0.2),
        MAT_RUBBER => Material {
            plain: true,
            ..mat(Vec3::new(0.028, 0.027, 0.026), 0.12, 12.0, 0.15, 0.55)
        },
        MAT_LAMP => Material {
            plain: true,
            ..mat(Vec3::new(0.35, 0.35, 0.31), 0.9, 80.0, 0.0, 0.0)
        },
        MAT_LAMP_RED => Material {
            plain: true,
            ..mat(Vec3::new(0.45, 0.03, 0.02), 0.90, 70.0, 0.0, 0.0)
        },
        MAT_STEEL => Material {
            plain: true,
            ..mat(Vec3::new(0.075, 0.072, 0.064), 0.45, 40.0, 0.6, 0.6)
        },
        MAT_GRILLE => Material {
            plain: true,
            ..mat(Vec3::new(0.030, 0.030, 0.022), 0.10, 16.0, 0.2, 0.3)
        },
        // MAT_HULL e qualquer outro id
        _ => mat(palette.hull_color(), 0.20, 28.0, 0.6, 0.55),
    }
}
