# Estágio 1: compilação em release (multi-stage para imagem final enxuta)
FROM rust:1-slim-bookworm AS builder

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY game-core ./game-core
COPY server ./server
COPY client ./client
COPY troops ./troops
COPY data/land-routes.json ./data/land-routes.json

RUN cargo build --release -p server --bin server --bin replay

# Estágio 2: imagem final enxuta com usuário sem privilégios
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system guerra \
    && useradd --system --gid guerra --home-dir /app --shell /usr/sbin/nologin guerra

WORKDIR /app
COPY --from=builder /src/target/release/server /app/server
COPY --from=builder /src/target/release/replay /app/replay
COPY data/world.json data/world.geojson data/countries.geojson data/sea-routes.json data/scenario.json data/scenario_world.json data/config.json data/techs.json /app/data/
COPY --from=builder /src/troops /app/troops

RUN mkdir -p /app/data/saves && chown -R guerra:guerra /app

USER guerra
EXPOSE 3000

ENV PORT=3000 \
    LOG_LEVEL=info \
    SAVES_DIR=/app/data/saves \
    TROOPS_DIR=/app/troops

HEALTHCHECK --interval=15s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:${PORT}/health || exit 1

ENTRYPOINT ["/app/server"]
