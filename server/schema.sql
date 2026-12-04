-- Esquema PostgreSQL para persistência de partidas, replays, contas e ranking do Guerra Mundial.
-- Aplicado automaticamente pelo servidor quando DATABASE_URL está configurado.

CREATE TABLE IF NOT EXISTS matches (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    schema_version INTEGER NOT NULL DEFAULT 3,
    tick_ms BIGINT NOT NULL DEFAULT 1000,
    state JSONB NOT NULL,
    tokens JSONB NOT NULL,
    replay_commands JSONB NOT NULL DEFAULT '[]'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE matches ADD COLUMN IF NOT EXISTS schema_version INTEGER NOT NULL DEFAULT 3;
ALTER TABLE matches ADD COLUMN IF NOT EXISTS tick_ms BIGINT NOT NULL DEFAULT 1000;
ALTER TABLE matches ADD COLUMN IF NOT EXISTS replay_commands JSONB NOT NULL DEFAULT '[]'::jsonb;

CREATE TABLE IF NOT EXISTS accounts (
    username TEXT PRIMARY KEY,
    password_hash TEXT NOT NULL,
    data JSONB NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
