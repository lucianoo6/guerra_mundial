# Guerra Mundial (estratégia em tempo real, no navegador)

Jogo de estratégia militar global em tempo real com **mapa realista escuro de fronteiras reais**, simbologia militar vetorial original, motor determinístico puro em Rust e servidor autoritativo.

## Arquitetura do workspace

- `game-core`: regras puras do jogo (economia, manutenção/suprimento, produção, **exércitos agrupados** com `FormArmy`/`SplitArmy`/`MoveArmy`/`RetreatArmy`, movimento por distância + terreno + Dijkstra na velocidade da unidade mais lenta, combate multi-tick com contra-ataques e retirada, conquista, condição de vitória, diplomacia/alianças, Fog of War com ocultação de rotas inimigas fora de visão, protocolo de deltas, PRNG determinístico, hash canônico e replay). Depende apenas de `serde`.
- `server`: Axum 0.7 + Tokio. Múltiplas partidas/salas simultâneas com **velocidade configurável por partida (`1x`, `2x`, `5x`, `10x`)**, autenticação por token, persistência versionada (`schema_version = 3` + migrações v1→v2→v3) em PostgreSQL (`JSONB`) ou disco (`data/saves/`), chat global/aliados, deltas filtrados por Fog of War, contas/perfil/ranking, administração, rate limiting, observabilidade (`tracing` JSON + Prometheus `/metrics`), health check `/health`, desligamento gracioso e utilitário CLI `replay`.
- `client/index.html`: arquivo único sem build step, mapa tático escuro sobre MapLibre com relevo sombreado local (sem servidor de tiles ou fontes externas), fronteiras de províncias e países (`/countries.geojson`), rótulos dinâmicos, simbologia militar SVG original com molduras acessíveis para daltonismo, **movimento visível interpolado com linha de rota pontilhada e ETA**, e painel de formação/divisão de exércitos e criação de salas com velocidade.
- `tools/build_world.py`: gera `data/world.json`, `data/world.geojson` (províncias reais com distâncias haversine, travessia marítima e biomas) e `data/countries.geojson` (fronteiras nacionais) a partir do Natural Earth (domínio público). O gerador hexagonal experimental foi arquivado em `tools/legacy/build_hex_world.py`.
- `tools/backup_restore.py`: rotina automatizada de backup/restauração com SHA-256 (arquivos locais ou PostgreSQL). Ver [docs/BACKUP_E_RECUPERACAO.md](docs/BACKUP_E_RECUPERACAO.md).
- `data/config.json`: balanceamento orientado por dados (unidades e modificadores de terreno).
- `data/scenario.json`: jogadores e territórios iniciais.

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

## Endpoints principais

- `GET /` — cliente web tático escuro (MapLibre + simbologia SVG)
- `GET /health` — health check (status, storage, uptime, partidas ativas, jogadores conectados)
- `GET /metrics` — métricas no formato Prometheus (duração média/p95/máx de tick, ticks lentos, partidas, conexões, snapshot bytes, RSS)
- `GET /troops-admin` — painel para cadastrar cinco imagens-base e gerar outras três direções por espelhamento
- `GET /api/troops`, `GET /troops/:id/:direction` — catálogo visual e imagens direcionais das tropas
- `GET /world.geojson`, `GET /countries.geojson` — geometria, terrenos e fronteiras nacionais do mapa
- `GET /api/matches`, `POST /api/matches` (`{ name, speed: 1|2|5|10 }`), `POST /api/matches/:id/join`, `GET /api/matches/:id/replay` — partidas, tokens e exportação de replay
- `GET /ws?match=<id>&token=<token>` — WebSocket autenticado (`Snapshot`, `Delta`, `Chat` e comandos)
- `POST /api/auth/register`, `POST /api/auth/login`, `GET /api/auth/me` — contas de jogador
- `GET /api/ranking`, `GET /api/profile/:username` — ranking e perfil
- `GET /api/admin/stats`, `POST /api/admin/matches/:id/stop` — administração
