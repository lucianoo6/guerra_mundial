# Guerra Mundial (estratégia em tempo real, no navegador)

Jogo de estratégia militar global em tempo real com **mapa realista escuro de fronteiras reais**, simbologia militar vetorial original, motor determinístico puro em Rust e servidor autoritativo.

> **Contribuindo (pessoas e IAs):** leia o [AGENTS.md](AGENTS.md) — fonte de verdade de arquitetura, configuração, convenções e checklist da CI.

## Arquitetura do workspace

- `game-core`: regras puras do jogo (economia, manutenção/suprimento, **construções em províncias** exigidas para produção e danificáveis em combate, **árvore de pesquisa tecnológica** com desbloqueios e bônus de atributos, **exércitos agrupados** com `FormArmy`/`SplitArmy`/`MoveArmy`/`RetreatArmy`, **ordens avançadas** `MoveArmyRoute`/`CancelArmyMove`/`AttackProvince`/`FortifyArmy`/`SetArmyPaused`, **operações aéreas e navais** sobre zonas marítimas com `LaunchAirMission` de retorno obrigatório e `NavalBombard`, **moral/estabilidade/ocupação**, **espionagem** `DeploySpy`, **mísseis táticos convencionais** `LaunchTacticalMissile` interceptáveis por Antiaérea, **IA determinística completa (`decide_bot_commands`)** usando a mesma interface `Command`/`apply` de humanos, **Pontos de Vitória (VP)** com províncias-chave de 5 VP, combate multi-tick, conquista, condição de vitória, diplomacia/alianças, Fog of War, protocolo de deltas, PRNG determinístico, hash canônico e replay). Depende apenas de `serde`.
- `server`: Axum 0.7 + Tokio. Múltiplas partidas/salas simultâneas com **seleção de cenário (`south_america` 2 nações ou `world_50` 50 nações)**, **velocidade configurável por partida (`1x`, `2x`, `5x`, `10x`)**, **preenchimento de vagas com bots (`fill_bots`)**, **entrada humana assumindo vaga de bot no meio da partida**, **auto-bot temporário para humanos ausentes** (devolvendo controle ao reconectar), autenticação por token, persistência versionada (`schema_version = 6` + migrações v1→v2→v3→v4→v5→v6) em PostgreSQL (`JSONB`) ou disco (`data/saves/`), chat global/aliados, deltas filtrados por Fog of War, webhook opcional de alertas de ataque (`ATTACK_WEBHOOK_URL`), contas/perfil/ranking, administração, rate limiting, observabilidade (`tracing` JSON + Prometheus `/metrics`), health check `/health`, desligamento gracioso e utilitário CLI `replay`.
- `client/index.html` + `client/css/*.css` + `client/js/*.js`: cliente sem build step — o servidor (`server/src/client_page.rs`) troca cada linha `/*@include …*/` / `//@include …` do `index.html` pelo arquivo correspondente e entrega uma página única com um só script inline (a ordem dos arquivos `NN-*.js` é a ordem de execução); mapa tático escuro sobre MapLibre com relevo sombreado local (sem servidor de tiles ou fontes externas), **zonas marítimas navegáveis sob os continentes**, fronteiras de províncias e países (`/countries.geojson`), rótulos dinâmicos, simbologia militar SVG original (7 tipos de unidade) com paleta para 50 nações e molduras acessíveis para daltonismo, movimento visível interpolado com linha pontilhada e ETA, **barra superior com recursos e produção/consumo por tick**, **5 painéis organizados por abas** (`Província`, `Exército`, `Pesquisa`, `Diplomacia & Chat` com busca e placar VP Top 5, `Central de Eventos` unificada com filtros e alerta de ataques), guia interativo de **Primeiros Passos**, **interface mobile tátil** com navegação inferior e bottom sheet, e **internacionalização instantânea `pt-BR` / `en`**.
- `tools/build_world.py`: gera `data/world.json`, `data/world.geojson` (559 províncias terrestres reais + 179 zonas marítimas conectadas automaticamente às 302 províncias costeiras, distâncias haversine e biomas) e `data/countries.geojson` (fronteiras nacionais) a partir do Natural Earth (domínio público). O gerador hexagonal experimental foi arquivado em `tools/legacy/build_hex_world.py`.
- `tools/backup_restore.py`: rotina automatizada de backup/restauração com SHA-256 (arquivos locais ou PostgreSQL). Ver [docs/BACKUP_E_RECUPERACAO.md](docs/BACKUP_E_RECUPERACAO.md).
- `data/config.json`: balanceamento orientado por dados (unidades, terrenos, construções, VP de província-chave e parâmetros de combate).
- `data/techs.json`: árvore original de pesquisa tecnológica (custos, tempos, pré-requisitos e efeitos).
- `data/scenario.json`: cenário regional (Teatro Sul-Americano, 2 nações).
- `data/scenario_world.json`: cenário mundial de escala (50 nações com territórios e exércitos iniciais, meta de 220 VP).

## Como rodar

### Local (Rust)
```bash
python3 tools/build_world.py     # 1x: gera data/world.json e data/world.geojson
cargo test --workspace           # testes unitários do motor e do servidor
cargo run -p server --bin server # sobe o servidor em http://localhost:3000
```

### Docker Compose (dev e homologação)
```bash
cp .env.example .env
docker compose up --build        # servidor + PostgreSQL com persistência em volume
```
Para homologação (staging) separada:
```bash
docker compose -f docker-compose.yml -f docker-compose.staging.yml --env-file .env.staging up -d --build
```

### Verificar replay determinístico
```bash
curl http://localhost:3000/api/matches/default/replay > replay.json
cargo run -p server --bin replay -- --replay replay.json
```

### Backup e recuperação
```bash
python3 tools/backup_restore.py backup --saves data/saves --out backups
python3 tools/backup_restore.py restore --archive backups/<arquivo>.tar.gz --saves data/saves
python3 tools/backup_restore.py self-test
```

### Variáveis de ambiente

Veja `.env.example`:
- `PORT`: porta HTTP/WS (padrão `3000`).
- `LOG_LEVEL` (ou `RUST_LOG`): nível de log JSON (`error`, `warn`, `info`, `debug`, `trace`; padrão `info`).
- `DATABASE_URL`: conexão PostgreSQL (`postgres://...`). Sem ela, usa `SAVES_DIR` (`data/saves`).
- `SAVES_DIR`: diretório de snapshots locais (padrão `data/saves`).
- `ADMIN_TOKEN`: token para `/api/admin/*` via cabeçalho `X-Admin-Token`.
- `ATTACK_WEBHOOK_URL`: opcional (`http://host:porta/caminho`); quando definido, o servidor envia `POST` JSON assíncrono sempre que uma província controlada por humano sofrer ataque.

## Limites de escala medidos (E1 — 50 nações)

Medições obtidas com o teste automatizado `e1_teste_de_carga_50_nacoes_com_bots_dentro_do_orcamento` sobre o mapa global real (`data/world.json`: 738 províncias = 559 terrestres + 179 zonas marítimas; `data/scenario_world.json`: **50 nações** todas ativas com IA, 300 ticks, 5.360 comandos de bot aplicados):

| Métrica | Build `--release` | Build debug |
|---|---:|---:|
| Duração média de tick (`avg`) | **2,27 ms** | 26,95 ms |
| Percentil 95 (`p95`) | **3,15 ms** | 44,35 ms |
| Pico máximo (`max`) | **4,22 ms** | 56,63 ms |
| Snapshot inicial por jogador (JSON com Fog of War) | **136 KB** (`136.382 B`) | 136 KB |
| Delta incremental (amostrado a cada 10 ticks) | **26,9 KB** méd. / **55,6 KB** máx. | 26,9 KB / 55,6 KB |
| Snapshot completo da sala salvo em disco (50 nações + replay) | **934 KB** (`933.747 B`) | 934 KB |

- **Folga operacional (`--release`):** em velocidade `1x` (orçamento de `1.000 ms/tick`), uma sala mundial de 50 nações consome menos de **0,5%** do orçamento de CPU por tick; mesmo em velocidade `10x` (`100 ms/tick`), consome **< 4,3%** no pico.
- **Campanhas longas (E3):** `e3_campanha_48_horas_sobrevive_a_reinicios_sem_perda` simula **48 horas** (`172.800` ticks) atravessando 3 reinícios completos do servidor com validação bit-a-bit via hash SHA-256 canônico.

## Endpoints principais

- `GET /` — cliente web tático escuro (MapLibre + simbologia SVG)
- `GET /health` — health check (status, storage, uptime, partidas ativas, jogadores conectados)
- `GET /metrics` — métricas no formato Prometheus (duração média/p95/máx de tick, ticks lentos, partidas, conexões, snapshot bytes, RSS)
- `GET /troops-admin` — painel para cadastrar cinco imagens-base e gerar outras três direções por espelhamento
- `GET /api/troops`, `GET /troops/:id/:direction` — catálogo visual e imagens direcionais das tropas
- `GET /world.geojson`, `GET /countries.geojson` — geometria, terrenos e fronteiras nacionais do mapa
- `GET /assets/flags/flags.css`, `GET /assets/flags/flags.png` — sprites locais de bandeiras nacionais (`flat` 32px, [World-Flag-Sprites](https://github.com/lukaswhite/World-Flag-Sprites), licença MIT em `client/assets/flags/LICENSE.txt`)
- `GET /api/matches`, `POST /api/matches` (`{ name, speed: 1|2|5|10, scenario: "south_america"|"world_50", fill_bots: true|false }`), `POST /api/matches/:id/join`, `GET /api/matches/:id/replay` — partidas, tokens, bots e exportação de replay
- `GET /ws?match=<id>&token=<token>` — WebSocket autenticado (`Snapshot`, `Delta`, `Chat` e comandos)
- `POST /api/auth/register`, `POST /api/auth/login`, `GET /api/auth/me` — contas de jogador
- `GET /api/ranking`, `GET /api/profile/:username` — ranking e perfil
- `GET /api/admin/stats`, `POST /api/admin/matches/:id/stop` — administração
