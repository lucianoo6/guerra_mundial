//! Sprites de construções (props) gerados pelo `tools/sprite-gen` e embutidos no binário.
//!
//! Cada construção tem a imagem em 256 px, a versão `128/` e as máscaras de equipe
//! (`*_mask.png`), que o cliente usa para tingir com a cor do dono da província.

/// Bytes de uma construção: (256 px, máscara 256, 128 px, máscara 128, mapa de altura 256).
struct PropAsset {
    name: &'static str,
    full: &'static [u8],
    full_mask: &'static [u8],
    small: &'static [u8],
    small_mask: &'static [u8],
    height: &'static [u8],
}

macro_rules! prop {
    ($name:literal) => {
        PropAsset {
            name: $name,
            full: include_bytes!(concat!("../../client/assets/props/", $name, ".png")),
            full_mask: include_bytes!(concat!("../../client/assets/props/", $name, "_mask.png")),
            small: include_bytes!(concat!("../../client/assets/props/128/", $name, ".png")),
            small_mask: include_bytes!(concat!(
                "../../client/assets/props/128/",
                $name,
                "_mask.png"
            )),
            height: include_bytes!(concat!("../../client/assets/props/", $name, "_height.png")),
        }
    };
}

const PROPS: [PropAsset; 7] = [
    prop!("airbase"),
    prop!("barracks"),
    prop!("depot"),
    prop!("factory"),
    prop!("fortification"),
    prop!("port"),
    prop!("radar"),
];

/// Devolve o PNG da construção `name`, ou `None` se o nome não for conhecido.
pub fn prop_image(name: &str, small: bool, mask: bool, height: bool) -> Option<&'static [u8]> {
    let asset = PROPS.iter().find(|p| p.name == name)?;
    if height {
        return Some(asset.height);
    }
    Some(match (small, mask) {
        (false, false) => asset.full,
        (false, true) => asset.full_mask,
        (true, false) => asset.small,
        (true, true) => asset.small_mask,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_MAGIC: &[u8] = b"\x89PNG";

    #[test]
    fn todas_as_variantes_sao_png() {
        for p in &PROPS {
            for (small, mask, height) in [
                (false, false, false),
                (false, true, false),
                (true, false, false),
                (true, true, false),
                (false, false, true),
            ] {
                let bytes = prop_image(p.name, small, mask, height).expect("prop conhecido");
                assert!(
                    bytes.starts_with(PNG_MAGIC),
                    "{} {small} {mask} {height}",
                    p.name
                );
            }
        }
    }

    #[test]
    fn nome_desconhecido_ou_com_caminho_e_recusado() {
        assert!(prop_image("../troops/registry", false, false, false).is_none());
        assert!(prop_image("castelo", true, false, false).is_none());
    }
}
