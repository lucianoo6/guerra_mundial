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

## 2. Mapa Figma → jogo (implementado)

| Elemento do Figma | No client | Dado ou comando real |
|---|---|---|
| Topbar: facção | `.top-faction` / `#myFaction` | `state.players[viewer].name` + bandeira |
| Topbar: Funds/Metal/Oil +delta | `.top-res-pill` | `resources` + `computeEconomyRates()` |
| Topbar: Active Research + barra | `#topResearchPill` | `active_research.{ticks_left,ticks_total}` → abre a árvore |
| Topbar: Turn 42 | `#turnBlock` (TICK) | `state.tick` e velocidade da partida → abre o Registro |
| Launcher Diplomacy & Intel | `#btnOpenDipModal` | propostas de aliança pendentes (badge) |
| Launcher Victory Report | `#btnOpenVictory` | aparece quando `state.finished`; badge = posição no ranking |
| Alertas (Supply / Combat) | `#warAlerts` | exércitos sem suprimento, frentes com contato hostil, eventos não lidos |
| Painel Selected Unit | `#unitPanel` | exército selecionado: HP somado/máx, % suprido, ATK/DEF somados, km/tick mínimo, ETA |
| Barra de ações Move/Attack/Entrench/Split | `#warActionBar` | `MoveArmy`, `AttackProvince`, `FortifyArmy`, `SplitArmy` (+ Rota, Pausar, Parar, Recuar, Aéreo, Naval) |
| Posture | `.war-posture` | `ArmyStance` (Normal/Fortificado) → `FortifyArmy` |
| Theater Overview (minimapa) | `#miniMap` | centróides das províncias coloridos por dono; retângulo = viewport do MapLibre; clique centraliza |
| Camadas Political/Terrain/Supply/Diplomacy | `#warLayerBtns` | `mapLayerMode` |
| Modal Research & Technology | `#modalResearch` | `config.techs`, `StartResearch` |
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

Atalhos: `M` mover, `A` atacar, `R` rota, `H` fortificar, `S` dividir, `P` pausar, `X` parar,
`B` recuar, `O` ordem de batalha, `ESC` fecha overlays.

## 3. Elementos do Figma **não** implementados (sem backend)

Ficaram fora para não virar placeholder:

- **Barra "Organization"** do painel de unidade: o motor não modela organização. O painel usa Integridade e Suprimento.
- **Postura "Aggressive"**: só existem `Normal` e `Fortified` em `ArmyStance`.
- **Rating S, Score de comandante, Commendations e gráfico de poder por turno** do relatório de vitória:
  o motor não guarda histórico de pontuação nem medalhas.
- **Operações de inteligência com % de progresso** (Nightglass etc.): espionagem é instantânea (`DeploySpy`).

## 4. Telas e botões sugeridos

S1–S7 já foram implementados (ver §2). S8 e S9 aguardam aprovação.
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
| S8 | **Gráfico de campanha** no relatório de vitória | VP por tick de cada nação | histórico de VP por tick no servidor |
| S9 | **Configurações** (idioma, alertas, escala de unidades, som) | consolida os toggles espalhados | nenhum |

S9 pode ser feita só no client; S8 precisa de histórico de VP por tick no servidor.
