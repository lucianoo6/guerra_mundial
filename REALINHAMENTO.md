# Realinhamento do projeto "Guerra Mundial" — Progresso

## Fase V: Visual (prioridade 1)
- [x] **V1. Voltar a províncias de fronteira real** — `tools/build_world.py` gera `data/world.json`, `data/world.geojson` (559 províncias com `terrain`) e `data/countries.geojson` (257 países, linhas de fronteira nacional + centróides/áreas). `build_hex_world.py` movido para `tools/legacy/build_hex_world.py`. Servidor expõe `/countries.geojson`.
- [x] **V2. Estilo de mapa realista e escuro** — Oceano azul-marinho escuro com grade marítima discreta, cores de terreno dessaturadas + relevo sombreado próprio em `<canvas>` (sem servidor de tiles externo), tintagem translúcida por dono, fronteiras finas de província + grossas de país + destaque de país/província selecionados, rótulos HTML de países/províncias (sem servidor de fontes externo) e emblemas originais por facção.
- [x] **V3. Ícones militares** — Simbologia militar vetorial original em SVG (grade 24×18, traço 1.8px) para Infantaria, Blindado, Artilharia, Aviação e Marinha; marcadores agrupados por exército/província com contagem, barra de vida, alerta de suprimento e estado (posição/marcha/combate/recuo); formas de moldura distintas por facção para acessibilidade a daltonismo; escala suave em 3 níveis de zoom.
- [x] **V4. Remover a identidade pixel art** — Removidos fontes pixeladas, scanlines, texturas pixel art e paleta retrô; aplicada interface tática escura moderna sem requisições externas além do CDN MapLibre já utilizado.

## Fase J: Jogabilidade (prioridade 2)
- [x] **J1. Movimento visível** — `Movement` agora carrega `ticks_total` no trecho atual; cliente interpola suavemente a posição das tropas em 60fps entre centróides com linha pontilhada de rota (e ponto de destino) + ETA em ticks e tempo real; Fog of War no servidor remove completamente unidades/exércitos inimigos fora de visão e oculta waypoints fora de visão das rotas inimigas visíveis (coberto por teste automatizado `fog_nao_revela_rotas_inimigas_fora_da_visao`).
- [x] **J2. Exércitos (grupos de unidades)** — Modelo `Army` em `game-core` agrupando unidades que marcham juntas na velocidade da unidade mais lenta (Dijkstra por exército), compartilham suprimento/combate e se juntam automaticamente ao chegar sobre exército aliado próprio parado; comandos `FormArmy`, `SplitArmy`, `MoveArmy` e `RetreatArmy` (mantendo compatibilidade com `Move`/`Retreat`); UI para selecionar múltiplas unidades, formar exército, mover e dividir no destino; coberto por testes unitários e migração de snapshot v2 → v3.
- [x] **J3. Velocidade de jogo** — Presets de velocidade configuráveis por partida (`1x` = 1000ms, `2x` = 500ms, `5x` = 200ms, `10x` = 100ms) na criação de sala (`POST /api/matches`), persistidos em `MatchRecord` (v3 + coluna `tick_ms` no PostgreSQL) e enviados no `Snapshot` WebSocket para cálculo de ETA e interpolação; teste `mesma_partida_em_velocidades_diferentes_gera_mesmo_hash` garante determinismo idêntico entre velocidades diferentes.
- [ ] **J4. Ordens avançadas**
- [ ] **J5. Construções nas províncias**
- [ ] **J6. Pesquisa**
- [ ] **J7. Aéreo e naval**
- [ ] **J8. Profundidade posterior**

## Fase E: Escala (prioridade 3)
- [ ] **E1. Dezenas de jogadores por partida**
- [ ] **E2. Bots completos**
- [ ] **E3. Campanhas longas**

## Fase U: Interface (prioridade 4)
- [ ] **U1. Painéis completos, mobile e internacionalização**
