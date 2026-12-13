//! Monta a página do cliente a partir de `client/index.html` e das partes em
//! `client/css` e `client/js`.
//!
//! O modelo contém linhas-marcador (`/*@include css/x.css*/` dentro do
//! `<style>` e `//@include js/x.js` dentro do `<script>`). Cada marcador é
//! trocado pelo conteúdo do arquivo, embutido no binário na compilação. A
//! página final continua sendo um único documento com um único script inline,
//! então a ordem de execução e o escopo global são os mesmos de antes da divisão.

use std::sync::OnceLock;

const TEMPLATE: &str = include_str!("../../client/index.html");

/// Partes do cliente, pelo caminho usado nos marcadores do modelo.
const PARTS: &[(&str, &str)] = &[
    (
        "css/01-base.css",
        include_str!("../../client/css/01-base.css"),
    ),
    (
        "css/02-map-markers.css",
        include_str!("../../client/css/02-map-markers.css"),
    ),
    (
        "css/03-hud-layout.css",
        include_str!("../../client/css/03-hud-layout.css"),
    ),
    (
        "css/04-screens.css",
        include_str!("../../client/css/04-screens.css"),
    ),
    (
        "js/00-troop-scale.js",
        include_str!("../../client/js/00-troop-scale.js"),
    ),
    ("js/01-i18n.js", include_str!("../../client/js/01-i18n.js")),
    (
        "js/00-country-codes.js",
        include_str!("../../client/js/00-country-codes.js"),
    ),
    (
        "js/02-symbols.js",
        include_str!("../../client/js/02-symbols.js"),
    ),
    (
        "js/03-state-ui-core.js",
        include_str!("../../client/js/03-state-ui-core.js"),
    ),
    (
        "js/04-map-labels.js",
        include_str!("../../client/js/04-map-labels.js"),
    ),
    (
        "js/04-map-setup.js",
        include_str!("../../client/js/04-map-setup.js"),
    ),
    (
        "js/05-network.js",
        include_str!("../../client/js/05-network.js"),
    ),
    (
        "js/06-movement-anim.js",
        include_str!("../../client/js/06-movement-anim.js"),
    ),
    (
        "js/07-naval.js",
        include_str!("../../client/js/07-naval.js"),
    ),
    (
        "js/07-order-preview.js",
        include_str!("../../client/js/07-order-preview.js"),
    ),
    (
        "js/07-route-editor.js",
        include_str!("../../client/js/07-route-editor.js"),
    ),
    (
        "js/08-troop-sprites.js",
        include_str!("../../client/js/08-troop-sprites.js"),
    ),
    (
        "js/09-props.js",
        include_str!("../../client/js/09-props.js"),
    ),
    (
        "js/10-sensors-radar.js",
        include_str!("../../client/js/10-sensors-radar.js"),
    ),
    (
        "js/11-render.js",
        include_str!("../../client/js/11-render.js"),
    ),
    (
        "js/12-ui-shell.js",
        include_str!("../../client/js/12-ui-shell.js"),
    ),
    ("js/13-hud.js", include_str!("../../client/js/13-hud.js")),
    (
        "js/14-screens.js",
        include_str!("../../client/js/14-screens.js"),
    ),
];

/// Página completa do cliente, montada uma vez por processo.
pub fn index_html() -> &'static str {
    static PAGE: OnceLock<String> = OnceLock::new();
    PAGE.get_or_init(|| assemble(TEMPLATE, PARTS))
}

/// Caminho referenciado por uma linha-marcador, se a linha for um marcador.
fn include_target(line: &str) -> Option<&str> {
    let trimmed = line.trim_end_matches(['\n', '\r']);
    trimmed
        .strip_prefix("//@include ")
        .or_else(|| {
            trimmed
                .strip_prefix("/*@include ")
                .and_then(|rest| rest.strip_suffix("*/"))
        })
        .map(str::trim)
}

fn assemble(template: &str, parts: &[(&str, &str)]) -> String {
    let parts_len: usize = parts.iter().map(|(_, content)| content.len()).sum();
    let mut page = String::with_capacity(template.len() + parts_len);
    for line in template.split_inclusive('\n') {
        let Some(target) = include_target(line) else {
            page.push_str(line);
            continue;
        };
        let content = parts
            .iter()
            .find(|(path, _)| *path == target)
            .map(|(_, content)| *content)
            .unwrap_or_else(|| panic!("client/index.html inclui parte desconhecida: {target}"));
        // Cada parte já termina com a quebra de linha que substitui a do marcador.
        page.push_str(content);
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagina_montada_nao_tem_marcadores_e_usa_todas_as_partes() {
        let page = index_html();
        assert!(
            !page.contains("@include "),
            "sobrou marcador sem substituir"
        );
        for (path, _) in PARTS {
            let marker_count = TEMPLATE
                .lines()
                .filter(|line| include_target(line) == Some(path))
                .count();
            assert_eq!(marker_count, 1, "{path} deve aparecer uma vez no modelo");
        }
        assert_eq!(
            page.matches("<script>").count(),
            1,
            "um único script inline"
        );
        assert!(page.contains("function render()"));
    }

    #[test]
    fn todo_arquivo_de_client_css_e_js_esta_registrado_em_parts() {
        let client_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../client");
        for folder in ["css", "js"] {
            let entries = std::fs::read_dir(client_dir.join(folder))
                .unwrap_or_else(|e| panic!("não foi possível listar client/{folder}: {e}"));
            for entry in entries {
                let name = entry.expect("entrada de diretório legível").file_name();
                let part = format!("{folder}/{}", name.to_string_lossy());
                if !part.ends_with(&format!(".{folder}")) {
                    continue;
                }
                assert!(
                    PARTS.iter().any(|(path, _)| *path == part),
                    "client/{part} existe mas não está em PARTS (ver AGENTS.md §5)"
                );
            }
        }
    }

    #[test]
    fn marcador_e_trocado_pelo_conteudo_da_parte() {
        let template =
            "<style>\n/*@include a.css*/\n</style>\n<script>\n//@include b.js\n</script>\n";
        let page = assemble(template, &[("a.css", "body{}\n"), ("b.js", "let x = 1;\n")]);
        assert_eq!(
            page,
            "<style>\nbody{}\n</style>\n<script>\nlet x = 1;\n</script>\n"
        );
    }
}
