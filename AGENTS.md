# AGENTS.md — Fonte de verdade do projeto "Guerra Mundial"

Este arquivo vale para **qualquer pessoa ou IA** (Claude, GPT/Codex, Copilot, Cursor, Gemini…)
que altere este repositório. Se algo aqui conflitar com o hábito do modelo, **vale este arquivo**.
Se conflitar com o código, o código está errado ou este arquivo está desatualizado: corrija um dos
dois no mesmo commit, nunca deixe os dois divergindo.

Regras marcadas com 🔒 são verificadas automaticamente pela CI (`tools/check_guardrails.py` e
testes do servidor). As demais são verificadas em revisão — e serão cobradas.

---

## 1. Alvo do projeto

Jogo de estratégia militar global **em tempo real, no navegador**, com:

- servidor **autoritativo** (o cliente nunca decide regra);
- motor **determinístico** (mesmo estado + mesmos comandos = mesmo hash, em qualquer velocidade);
- **Fog of War no servidor** (o cliente só recebe o que o jogador pode ver);
- balanceamento **orientado por dados** (`data/*.json`), não por constantes espalhadas;
- identidade visual única "Global Strategy HUD" ([docs/HUD.md](docs/HUD.md)).

Progresso e próximos passos: [REALINHAMENTO.md](REALINHAMENTO.md),
[FASE_2_MATURIDADE.md](FASE_2_MATURIDADE.md), [ROADMAP.md](ROADMAP.md).
Antes de começar algo grande, confira se já está planejado lá e atualize o item ao concluir.

## 2. Mapa do repositório (onde cada coisa mora)

| Caminho | Papel | Pode depender de |
|---|---|---|
| `game-core/` | regras puras: modelo, comandos, tick, combate, IA, visão, replay | só `serde` (sem I/O, relógio, rede ou aleatoriedade do SO) |
| `game-core/src/model.rs` | tipos do estado (`GameState`, `Army`, `Unit`, `Movement`…) | — |
| `game-core/src/config.rs` | `GameConfig`: todos os parâmetros de balanceamento + defaults | — |
| `game-core/src/commands.rs` | `Command` + `apply()`: **única porta de entrada** de ações | model, config |
| `game-core/src/engine.rs` + `engine/*.rs` | tick: economia, movimento, aéreo, interceptação, combate, conquista | model, config |
| `game-core/src/view.rs` | o que cada jogador vê (Fog of War, radar, contatos) | model, config |
| `game-core/src/bot.rs` | IA; só emite `Command`, igual a um humano | commands |
| `game-core/src/replay.rs` | PRNG determinístico, hash canônico, replay | — |
| `server/` | Axum/Tokio: partidas, WebSocket, contas, persistência, métricas | game-core |
| `server/src/client_page.rs` | monta a página do cliente a partir das partes | client/ |
| `server/src/migrations.rs` | migração de saves (`CURRENT_SCHEMA_VERSION`) | — |
| `client/index.html` | **só modelo**: HTML + linhas `@include` | — |
| `client/css/NN-*.css` | estilos; tokens em `01-base.css` (`:root`) | — |
| `client/js/NN-*.js` | cliente; ordem numérica = ordem de execução | — |
| `data/config.json` | valores de balanceamento usados em produção | — |
| `data/techs.json` | árvore tecnológica | — |
| `data/scenario*.json` | cenários | — |
| `troops/registry.json` | catálogo de tropas/sprites | — |
| `tools/` | geradores (mundo, rotas, sprites), backup, guardrails | — |

## 3. Regras de arquitetura (não negociáveis)

1. **Regra de jogo só no `game-core`.** Servidor e cliente não calculam dano, alcance, custo,
   visão, ETA oficial nem vitória. O cliente pode *exibir* e *interpolar*; quem decide é o core.
2. **Toda ação passa por `Command` → `commands::apply`.** Nada de mutar `GameState` direto de
   handler HTTP/WS ou de bot. Comando novo = variante em `Command`, validação em `apply` com
   `CommandError` descritivo, e teste.
3. **Determinismo.** Proibido no `game-core`: `HashMap`/`HashSet` em caminho que afete o
   resultado (use `BTreeMap`/`BTreeSet`), ponto flutuante em regra que entra no hash, relógio,
   `rand`, threads. Aleatoriedade só pelo PRNG de `replay.rs`.
4. **Fog of War no servidor.** Tudo que vai ao cliente sai de `view.rs` já filtrado. Nunca
   envie o estado completo para "esconder no cliente". Contato de radar é anônimo (blip).
5. **Persistência versionada.** Mudou um campo serializado do estado salvo? Use
   `#[serde(default)]` para compatibilidade **ou** suba `CURRENT_SCHEMA_VERSION` e escreva
   `migrate_vN_to_vN1` + teste com fixture.
6. **Uma implementação por conceito.** Antes de escrever uma função, procure (`grep`) se ela já
   existe — distância (`army_distance_km`, `Movement::leg_km`), cobertura de radar
   (`radar_coverage_for`), alcance (`provinces_in_army_range`), hostil visível
   (`has_visible_hostile_at`)… Reuse ou generalize; **não copie e ajuste**.

## 4. Configuração e números (anti-hardcode)

**Regra:** número que é *decisão de jogo* (alcance, dano, custo, tempo, raio, cooldown,
percentual, limite) **não** fica literal no código.

| Tipo de valor | Lugar |
|---|---|
| balanceamento global (raios, cooldowns, bônus) | campo em `GameConfig` (`config.rs`) + valor em `data/config.json` |
| atributos de unidade/construção/terreno | tabelas de `data/config.json` (`units`, `buildings`, `terrains`) |
| tecnologias | `data/techs.json` |
| tropas/sprites | `troops/registry.json` |
| constante técnica, não de balanceamento (ex.: nº de domínios de radar) | `const NOME_DESCRITIVO` no topo do módulo, com comentário |
| cor, fonte, espaçamento do cliente | variável CSS em `client/css/01-base.css` (`--accent`, `--panel`…) |
| texto exibido ao jogador | chave em `I18N` (`client/js/01-i18n.js`), **pt-BR e en** |

Receita para um parâmetro novo de balanceamento (mesmo padrão de `air_intercept_radius_km`):

```rust
// game-core/src/config.rs
fn default_meu_parametro_km() -> u32 {
    300
}
// em GameConfig:
#[serde(default = "default_meu_parametro_km")]
pub meu_parametro_km: u32,
// em impl Default for GameConfig:
meu_parametro_km: default_meu_parametro_km(),
```

```jsonc
// data/config.json
"meu_parametro_km": 300
```

No código: `state.config.meu_parametro_km` — nunca `300`.

Literais aceitáveis sem config: `0`, `1`, `100` como base de percentual, índices, capacidades de
buffer e valores fixados **dentro de testes**. Unidade no nome do campo (`_km`, `_ticks`, `_pct`,
`_milli`). Inteiros no core; percentual como inteiro (`50` = 50%).

## 5. Cliente (sem build step)

- 🔒 `client/index.html` é **modelo**: o `<style>` e o `<script>` inline contêm **apenas**
  linhas `/*@include css/…*/` e `//@include js/…`. Código novo vai em `client/css` ou `client/js`.
- 🔒 Todo arquivo de `client/css` e `client/js` está registrado em `PARTS`
  (`server/src/client_page.rs`) **e** tem exatamente um marcador no `index.html`.
- Arquivo novo: nome `NN-assunto.js` no ponto certo da ordem de execução; registre em `PARTS`
  e no `index.html`. Prefira ampliar o módulo do assunto a criar um `NN-misc.js`.
- O servidor embute o cliente com `include_str!`: **recompile o servidor** para ver mudanças.
- As partes compartilham o escopo global: não redeclare nomes existentes; procure antes.
- Sem dependência nova de CDN, framework, bundler ou requisição externa.
- 🔒 Sem `console.log`/`console.debug`/`debugger`.
- Cores e fontes só por variáveis CSS (`var(--accent)`); nada de hex solto em componente novo.
- Texto visível sempre via `I18N`, com as duas línguas.

## 6. HUD / interface

- Siga [docs/HUD.md](docs/HUD.md): tokens, Rajdhani / Share Tech Mono / Inter, cantos retos,
  chanfro de 12px em modal; cyan = aliado/seleção, amber = aviso, vermelho = hostil.
- **Nada de placeholder**: só entra na HUD o que está ligado a dado ou comando real.
- Tela nova é **proposta em `docs/HUD.md` antes** de ser implementada.

## 7. Qualidade de código

- Arquivo-fonte novo: alvo 200–400 linhas, 🔒 teto 800. Arquivos que já passam disso estão
  listados em `tools/guardrails.json` com o tamanho atual como teto e 🔒 **não podem crescer**:
  ao mexer neles, extraia um módulo (como em `engine/*.rs` e `client/js/*`) e baixe o teto.
  Arquivos de teste (`tests.rs`, `tests/`) ficam fora do teto.
- Funções focadas (< ~50 linhas), aninhamento ≤ 4, retorno antecipado.
- Rust: sem `unwrap()`/`expect()` em caminho alcançável por entrada de jogador ou rede; erros
  explícitos (`CommandError`, `Result`). 🔒 Sem `dbg!`, `todo!`, `unimplemented!`;
  🔒 sem `println!`/`eprintln!` no `game-core`.
- Visibilidade mínima: submódulos do engine usam `pub(super)`; só exporte o necessário.
- Identificadores em inglês; comentários, mensagens ao jogador e nomes de teste em **português**.
- Sem código morto, comentado ou "para depois". Sem duplicar lógica para "não quebrar nada".
- Sem segredos no código (variáveis de ambiente; ver `.env.example`).

## 8. Testes

- Mudança de regra no core = teste no core (`engine/tests.rs` ou `mod tests` do módulo).
- Bug corrigido = teste que falhava antes da correção.
- Nome do teste descreve o comportamento em português, ex.:
  `bonus_de_tecnologia_amplia_cobertura_de_radar_da_aeronave`.
- Determinismo/replay e migrações têm testes próprios — não os enfraqueça para passar.
- Corrija o código, não o teste (a não ser que o teste esteja errado — diga por quê no commit).

## 9. Checklist antes de commitar (= o que a CI roda)

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 tools/check_guardrails.py
for f in client/js/*.js; do node --check "$f"; done
```

Tudo verde, ou não está pronto. Nada de `#[allow(...)]` para calar o clippy sem justificativa
em comentário.

## 10. Commits

- Conventional Commits em português: `feat(aereo): …`, `fix(radar): …`, `refactor(engine): …`,
  `docs: …`, `test: …`, `chore: …`, `style: …`.
- Um assunto por commit; a mensagem explica **o porquê**.
- Nunca commite `.env`, `data/saves/`, zips ou binários gerados.

## 11. Proibido (resumo)

- ❌ Número de balanceamento literal no código.
- ❌ Regra de jogo no cliente ou no servidor fora do `game-core`.
- ❌ Mutar `GameState` sem passar por `Command`/`apply` (exceto o próprio tick do engine).
- ❌ Enviar ao cliente dado que o jogador não deveria ver.
- ❌ Código inline no `client/index.html`; arquivo de cliente fora de `PARTS`.
- ❌ Copiar uma função existente com pequenas alterações em vez de reutilizá-la.
- ❌ Fazer arquivo grande crescer; criar arquivo novo com mais de 800 linhas.
- ❌ Placeholder na HUD; texto sem i18n; cor/fonte fora dos tokens.
- ❌ Desligar lint, teste ou checagem para "passar a CI".
- ❌ Dependência nova (crate, CDN, pacote) sem justificativa no commit.
