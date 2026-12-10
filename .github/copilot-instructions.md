# Instruções para o GitHub Copilot

A fonte de verdade deste repositório é o arquivo [`AGENTS.md`](../AGENTS.md) na raiz. Leia e siga
todas as regras dele antes de sugerir ou gerar código. Em resumo:

- Regra de jogo só no `game-core`; toda ação passa por `Command` → `commands::apply`.
- Nenhum número de balanceamento literal: use `GameConfig` (`game-core/src/config.rs`) +
  `data/config.json`.
- Motor determinístico (`BTreeMap`, sem `rand`/relógio/float no hash); Fog of War no servidor.
- Cliente: `client/index.html` é só modelo; código vai em `client/js` / `client/css` e é
  registrado em `server/src/client_page.rs` (`PARTS`). Texto via `I18N` (pt-BR e en); cores via
  variáveis CSS.
- Reutilize funções existentes em vez de copiar; arquivos grandes não podem crescer.
- Antes de commitar: `cargo fmt`, `cargo clippy -D warnings`, `cargo test`,
  `python3 tools/check_guardrails.py`.
