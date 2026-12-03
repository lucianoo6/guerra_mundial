# Fase 2: maturidade do projeto "Guerra Mundial"

Acompanhamento de entregas por fase.

## Fase A: Confiabilidade

- [x] **A1. Integração contínua** — `.github/workflows/ci.yml` executando `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build --release`, teste offline do `build_world.py` e checagem JS do cliente.
- [x] **A2. Determinismo e replay** — PRNG determinístico (`rng_seed`/`rng_state`) e hash canônico SHA-256 em `game-core/src/replay.rs`, gravação automática de `(tick, player, Command)` por partida, exportação em `GET /api/matches/:id/replay`, utilitário `server/src/bin/replay.rs` e teste de 2.500 ticks comprovando determinismo e replay idênticos.
- [x] **A3. Observabilidade** — subscriber JSON para `tracing` configurável via `LOG_LEVEL`/`RUST_LOG`, métricas Prometheus em `GET /metrics` (duração média/p95/máxima de tick, ticks lentos > 50%, partidas ativas, conexões WS, tamanho do snapshot, RSS e uptime) e alerta em log quando o tick passa de 50% do intervalo.
- [x] **A4. Versionamento do estado salvo** — campo `schema_version` em `MatchRecord`, pipeline de migração `v1 -> v2` em `server/src/migrations.rs`, fixture legada `server/fixtures/match_v1.json` e testes automatizados de carga/migração e rejeição de versão desconhecida.
- [x] **A5. Backup e recuperação** — `tools/backup_restore.py` (arquivos `.tar.gz` + PostgreSQL `pg_dump`/`pg_restore` com verificação SHA-256 e `self-test` automatizado) e runbook `docs/BACKUP_E_RECUPERACAO.md`.
- [x] **A6. Deploy** — `Dockerfile` multi-stage com usuário sem privilégios e `HEALTHCHECK`, `docker-compose.yml` (dev), `docker-compose.staging.yml` (homologação), `.env.example`, endpoint `GET /health` e desligamento gracioso salvando todas as partidas e contas antes de encerrar. *(Nota: execução real de `docker compose up` pendente de daemon Docker no ambiente.)*

## Fase B: Segurança e conformidade

- [ ] **B1. Revisão de autoridade do servidor**
- [ ] **B2. Limites e proteção**
- [ ] **B3. Contas e abuso**
- [ ] **B4. LGPD**
- [ ] **B5. Propriedade intelectual**

## Fase C: Qualidade do jogo

- [ ] **C1. Configuração de balanceamento por dados**
- [ ] **C2. Bots**
- [ ] **C3. Balanceamento com simulação em massa**
- [ ] **C4. Anti-bola-de-neve**
- [ ] **C5. Tutorial e onboarding**
- [ ] **C6. Mobile**

## Fase D: Escala

- [ ] **D1. Rede eficiente**
- [ ] **D2. Várias partidas e vários servidores**
- [ ] **D3. Teste de carga**

## Fase E: Produto e comunidade

- [ ] **E1. Site e conta**
- [ ] **E2. Internacionalização**
- [ ] **E3. Chat e moderação**
- [ ] **E4. Temporadas e conteúdo**

## Fase F: Monetização

- [ ] **F1. Cosméticos e provedor de pagamento (sem pay-to-win)**
