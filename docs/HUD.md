# HUD — Identidade "Global Strategy HUD"

Fonte oficial: Figma Make **Global Strategy HUD**
(<https://www.figma.com/make/kkcwZ9IP43eHijIGvImnXD/Global-Strategy-HUD>).
Toda tela ou botão novo do client segue esta identidade. Regra do projeto:
**nada de placeholder** — só entra na HUD o que está ligado a dado ou comando real do jogo.
Telas novas são propostas aqui antes de serem implementadas.

## 1. Tokens

| Token | Valor | Uso |
|---|---|---|
| `--bg` | `#090c10` | fundo da sala de guerra |
| `--surface` | `#12161c` | superfícies sólidas |
| `--panel` | `rgba(18,22,28,.93)` + `backdrop-filter: blur(9px)` | painéis flutuantes |
| `--border` / `--border-hi` | `#2a323d` / `#46515e` | divisórias / contorno de modal |
| `--text` / `--muted` | `#f4f2ef` / `#9aa5b4` | texto / rótulos |
| `--accent` (cyan) | `#38bdf8` | aliado, seleção, estado ativo |
| `--gold` (amber) | `#f59e0b` (dourado vitória `#e7b653`) | aviso, vitória |
| `--red` | `#ef4444` | hostil, combate |
| `--green` | `#62d7a1` | saldo positivo, pronto |

Tipografia: **Rajdhani** 600/700 em CAIXA ALTA com letter-spacing (títulos, rótulos e botões),
**Share Tech Mono** (números, ticks, códigos) e **Inter** (texto corrido).

Formas: cantos retos; modal com chanfro `clip-path` de 12px; borda-esquerda de 2px colorida
em alertas e launchers; estado ativo com `box-shadow: inset 0 -2px var(--accent)`; grade tática
de fundo; ícones de linha 24×24 com `stroke-width 1.7` e `linecap square`.

## 2. Direção visual do mapa (proposta aprovada)

O mapa deve comunicar **teatro de operações**, não serviço de navegação. A base usa cartografia vetorial própria sobre `world.geojson`, sem imagens de satélite externas: oceano azul profundo com grade discreta, terrenos em paleta tática dessaturada e relevo procedural sutil. Fronteiras, névoa, rotas, seleção e camadas de jogo permanecem legíveis acima dessa base. A textura não deve competir com unidades ou informação operacional. O globo continua disponível como projeção, mas a identidade visual não depende de fotografia real.

## 3. Mapa Figma → jogo (implementado)

| Elemento do Figma | No client | Dado ou comando real |
|---|---|---|
| Topbar: facção | `.top-faction` / `#myFaction` | `state.players[viewer].name` + bandeira |
| Topbar: Funds/Metal/Oil +delta | `.top-res-pill` | `resources` + `computeEconomyRates()` |
| Topbar: Active Research + barra | `#topResearchPill` | `active_research.{ticks_left,ticks_total}` → abre a árvore |
| Topbar: Turn 42 | `#turnBlock` (TICK) | `state.tick` (sem vírgula) e velocidade da partida em 2 linhas (`TICK 1x` + contador; `ms/tick` no tooltip) → abre o Registro |
| Launcher Diplomacy & Intel | `#btnOpenDipModal` | propostas de aliança pendentes (badge) |
| Launcher Victory Report | `#btnOpenVictory` | aparece quando `state.finished`; badge = posição no ranking |
| Alertas (Supply / Combat) | `#warAlerts` | exércitos sem suprimento, frentes com contato hostil, eventos não lidos |
| Painel Selected Unit | `#unitPanel` | exército selecionado: HP somado/máx, % suprido, ATK/DEF somados, km/tick mínimo, ETA |
| Barra de ações Move/Attack/Entrench/Split | `#warActionBar` | `MoveArmy`, `AttackProvince`, `FortifyArmy`, `SplitArmy` (+ Rota, Pausar, Parar, Recuar, Aéreo, Naval) |
| Posture | `.war-posture` | `ArmyStance` (Normal/Fortificado) → `FortifyArmy` |
| Theater Overview (minimapa) | `#miniMap` | centróides das províncias coloridos por dono; retângulo = viewport do MapLibre; clique centraliza |
| Camadas Political/Terrain/Supply/Diplomacy | `#warLayerBtns` | `mapLayerMode` |
| Modal Research & Technology | `#modalResearch` | `config.techs`, `StartResearch`, progresso radial SVG (`.war-ring`), validação de custo (`canAffordCost`) |
| Modal Diplomacy & Intelligence | `#modalDiplomacy` | alianças, VP, `DeploySpy`, `ProposeAlliance`/`AcceptAlliance`/`BreakAlliance` |
| Drawer Turn Resolution | `#modalTurnLog` | feed unificado de eventos, filtros, “ver no mapa”, “ciente” zera os não lidos |
| Modal Victory Report | `#modalVictory` | vencedor, VP/meta, ranking, províncias, techs, unidades, eventos de combate |

### Telas novas no estilo da HUD (aprovadas e implementadas)

| # | Tela | No client | Dado ou comando real |
|---|---|---|---|
| S1 | Sala de Operações (lobby) | `#btnLobby` no header → `#modalLobby` | `GET /api/matches` (salas, nações, bots, VP, meta, vencedor), `POST /api/matches/{id}/join`, `POST /api/matches` via modal Nova Sala. Abre sozinho quando não há partida conectada (desktop). No desktop os selects antigos do header ficam ocultos; no mobile continuam. |
| S2 | Dossiê de Província | `#provPanel` (inferior-esquerdo, só com província selecionada e sem exército) | terreno DEF/MOV, moral, VP, província-chave, renda, ocupação, construções com HP (ou "Sem inteligência" sob névoa), fila local de produção/obras com ETA; ações Mobilizar/Construir (aba Província), Míssil, Espionar/Sabotar (`DeploySpy`) e Centralizar, com o mesmo estado habilitado dos botões originais |
| S4 | Ordem de Batalha | launcher `#btnOpenOob` (badge = nº de exércitos) → `#modalOob`, atalho `O` | todos os exércitos próprios: composição, posição, status (em marcha/ETA, pausado, ataque, missão aérea, bombardeio, fortificado, sem suprimento), integridade, ATK/DEF; filtros; clique seleciona e centraliza |
| S5 | Fila de Produção & Obras | launcher compacto `#btnOpenQueue` (badge = ordens próprias) → `#modalQueue` | `state.production`, `state.constructions` e `state.missiles` (próprios e hostis): progresso (ticks totais vêm de `build_ticks` / `ticks_total`), ETA em ticks e tempo real; filtros; clique abre o dossiê da província |
| S3 | Central de Comunicações | launcher compacto `#btnOpenComms` (badge = não lidas) → drawer `#modalComms` | mensagens `Chat` do WebSocket (Global/Aliados), envio pelo mesmo comando `Chat`; o chat da aba lateral continua funcionando |
| S7 | Perfil do Comandante & Ranking | botões Conta/Ranking do header → `#modalCommander` (substitui os modais antigos) | `/api/auth/login`, `/register`, `/logout`, `/me` e `/api/ranking`: pontuação, V/D, partidas, aproveitamento, posição global, partida vinculada à conta |
| S6 | Velocidade real | `#speedCtl` na topbar (⏸ 1x 2x 5x 10x) | mensagem WebSocket `SetSpeed { speed, paused }` → `MatchRoom::set_speed`; o servidor transmite `Speed` a todos. **Regra:** só o único comandante humano da sala pode alterar (salas com 2+ humanos ficam travadas, com o motivo no tooltip). A velocidade nova é salva; a pausa não sobrevive a um reinício do servidor |
| S8 | Gráfico de campanha | aba **Campanha** do `#modalVictory` | `GET /api/matches/{id}/vp_history`: o servidor amostra o VP de cada nação a cada 10 ticks e no tick final (`server/src/vp_history.rs`). Acima de 240 amostras guarda uma a cada duas e dobra o intervalo. Persistido no `MatchRecord` (arquivo) e na coluna `vp_history` (Postgres). Partidas salvas antes disso começam o histórico no tick em que foram carregadas. Linhas: top 8 nações + a sua (cyan); vencedor em dourado; meta de VP tracejada; tooltip por tick |
| S9 | Configurações | botão de engrenagem `#btnSettings` no header → `#modalSettings` | só client, salvo em `localStorage('gw_settings')`: idioma (mesmo efeito do `#langSelect`), guia inicial de novo, aviso de ataque na tela, notificações do navegador (pede permissão; desabilitado se negada), sinal sonoro WebAudio em alertas de ataque e mensagens recebidas + volume e botão Testar, escala das unidades 75–150% (multiplica `getUnitScale`), restaurar padrões |

Atalhos: `M` mover, `A` atacar, `R` rota, `H` fortificar, `S` dividir, `P` pausar, `X` parar,
`B` recuar, `O` ordem de batalha, `ESC` fecha overlays.

## 4. Elementos do Figma **não** implementados (sem backend)

Ficaram fora para não virar placeholder:

- **Barra "Organization"** do painel de unidade: o motor não modela organização. O painel usa Integridade e Suprimento.
- **Postura "Aggressive"**: só existem `Normal` e `Fortified` em `ArmyStance`.
- **Rating S, Score de comandante e Commendations** do relatório de vitória: o motor não tem medalhas
  nem nota de desempenho. (O gráfico por turno virou a aba Campanha, com VP real — S8.)
- **Operações de inteligência com % de progresso** (Nightglass etc.): espionagem é instantânea (`DeploySpy`).

## 5. Telas e botões sugeridos

S1–S9 já foram implementados (ver §2). Novas telas entram aqui como proposta antes de serem feitas.
Ordenados por valor para o jogador. Cada um diz o que precisaria de backend.

| # | Tela ou botão | O que faz | Backend necessário |
|---|---|---|---|
| S1 | ~~Lobby / Sala de Operações~~ | **implementado** | — |
| S2 | ~~Dossiê de Província~~ | **implementado** | — |
| S3 | ~~Central de Comunicações~~ | **implementado** | — |
| S4 | ~~Painel de Exércitos (Order of Battle)~~ | **implementado** | — |
| S5 | ~~Fila de Produção & Obras~~ | **implementado** | — |
| S6 | ~~Controle de velocidade real~~ | **implementado** (`SetSpeed`) | — |
| S7 | ~~Perfil do Comandante / Ranking~~ | **implementado** | — |
| S8 | ~~Gráfico de campanha~~ | **implementado** (`/vp_history`) | — |
| S9 | ~~Configurações~~ | **implementado** | — |

## 6. Convenções de UX, Notificações e Atualização por Tick

Ajustes e regras consolidadas em `client/index.html` para manter a HUD legível e responsiva em velocidades altas (`5x`/`10x`):

### Formatação de números, tempos e ticks
- **Recursos e custos** (`$`, metal, petróleo): formatados com separador de milhar via `fmtNum()` (ex.: `3,150`).
- **Valores de tick**: **nunca usar vírgula** em nenhum lugar da interface — exibir sempre o inteiro puro (`state.tick` → `37194`, `T:37194`).
- **Durações de construção e pesquisa**: exibidas em tempo legível via `formatEta()` (ex.: `1h07m`, `15m`) em vez de ticks brutos.

### Topbar direita (`#turnBlock` e `#speedCtl`)
- **`.top-turn` (`#turnBlock`)**: layout vertical em 2 linhas — cabeçalho `TICK` + badge de velocidade (`1x` ou `PAUSADO`) em `white-space: nowrap` no topo e contador puro (`String(state.tick)`) em destaque abaixo; o detalhe `ms/tick` fica apenas no `title` (tooltip).
- **`.top-speed` (`#speedCtl`)**: contraste reforçado nos botões `⏸ 1x 2x 5x 10x` para estados ocioso (`#94a3b8`), desabilitado legível (`#5b6774`) e ativo em ciano (`#38bdf8` / `#7dd3fc`).

### Pesquisa (`#modalResearch`)
- **Progresso radial SVG (`.war-ring`)**: anel circular `96×96px` (`#warResArc`, `#warResTime`, `#warResPct`) com brilho ciano durante a pesquisa, tempo restante via `formatEta()`, percentual concluído e estado finalizado em verde (`✓`).
- **Validação de início**: checagem real de recursos (`canAffordCost`) antes de habilitar o botão, exibindo o motivo exato quando bloqueado (`Outra pesquisa ativa` ou `Recursos insuficientes`).

### Toasts táticos empilháveis (`#toastStack`)
- Posicionados à direita (`right: 12px`, `top: 82px`, largura `256px`), alinhados abaixo de `#warAlerts`.
- Disparados por `detectProgressEvents()` via `showGameToast()` para 4 eventos:
  - **Unidade pronta** (`unit`)
  - **Construção concluída** (`bldg`)
  - **Pesquisa concluída** (`research`)
  - **Província conquistada** (`conquest`, rastreada via `prevOwnedProvs`)
- Até 4 toasts simultâneos, auto-dismiss em `5.2s`, som dedicado `playAlertTone('progress')`, e clique interativo (centraliza a província no mapa ou abre `#modalResearch`).

### Estabilidade de clique sob velocidade alta (`5x`/`10x`)
- **Regra de renderização**: funções chamadas a cada tick dentro de `render()` / `syncWarHud()` **não podem** destruir e recriar o DOM (`replaceChildren()` / `innerHTML`) quando apenas `ticks_left` ou `ETA` mudam — a `100 ms/tick` isso descarta cliques do usuário entre `mousedown` e `mouseup`.
- **Assinatura estrutural + atualização *in-place*** implementada em:
  - `renderResearch()` e `renderWarResearchModal()` (`lastWarResSig`)
  - `renderWarDiplomacyModal()` (`lastWarDipSig`)
  - `renderRoster()` (`lastRosterSig` sem `ticks_left`, atualização em `[data-roster-status]`)
  - `renderOob()` (`oobSig`, atualização em `[data-oob-sub]`)
  - `renderQueue()` (`queueSig`, atualização em `[data-q-bar]`, `[data-q-pct]`, `[data-q-eta]`)

### Arsenal · Bots

A aba administrativa Bots lista país e cenário, importa um perfil JSON treinado e mostra seu desempenho de validação. O operador pode remover o vínculo para as próximas partidas.

Na mesma aba, Treinar bot abre os parâmetros da execução e uma tabela por época com partidas, vitórias, empates, derrotas, PV e tempo. O último treino pode ser cancelado, exportado como JSON ou selecionado para ativação.
