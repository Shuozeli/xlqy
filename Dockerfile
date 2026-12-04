# syntax=docker/dockerfile:1.7

FROM rust:1-bookworm AS rust-base
WORKDIR /workspace
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates pkg-config \
    && rm -rf /var/lib/apt/lists/*

FROM rust-base AS server-builder
COPY build_support ./build_support
COPY schema ./schema
COPY server ./server
# The server embeds part of data/ at compile time.
COPY data ./data
ENV XLQY3_SCHEMA_DIR=/workspace/schema/protocol
WORKDIR /workspace/server
RUN cargo build --release -p xlqy3-server

FROM debian:bookworm-slim AS server
WORKDIR /app
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=server-builder /workspace/server/target/release/server /usr/local/bin/xlqy3-server
# The server reads only data/; clients render from their own asset package.
COPY data ./data
# Accounts and saves: one SQLite file. Mount a volume on /data to keep them.
ENV XLQY_STORAGE_URL=sqlite:/data/save.sqlite3
VOLUME ["/data"]
EXPOSE 7003
ENTRYPOINT ["xlqy3-server"]
CMD ["--data", "/app/data", "--ws-plain-bind", "0.0.0.0:7003"]

# Building the graphical Bevy/WASM client target requires supplying `assets/`
# in the Docker build context (copyrighted game art is excluded from git).
FROM rust-base AS client-builder
RUN rustup target add wasm32-unknown-unknown \
    && cargo install trunk --locked
COPY build_support ./build_support
COPY schema ./schema
# xlqy-core compiles UI translation declarations and wire reads data/sprites/.
COPY data ./data
COPY assets ./assets
# The engine's wire envelope crate, shared with the server.
COPY server/engine/wire ./server/engine/wire
COPY client ./client
ENV XLQY3_SCHEMA_DIR=/workspace/schema/protocol
ARG XLQY_WS_URL=ws://localhost:7003/ws
# Static asset origin (this image's own nginx); the game server serves no assets.
ARG XLQY_ASSET_BASE=http://localhost:8893
ENV XLQY_WS_URL=${XLQY_WS_URL}
ENV XLQY_ASSET_BASE=${XLQY_ASSET_BASE}
WORKDIR /workspace/client
RUN trunk build --release

FROM nginx:1.27-alpine AS client
COPY --from=client-builder /workspace/client/dist /usr/share/nginx/html
COPY assets /usr/share/nginx/html/assets
COPY server/nginx-client.conf /etc/nginx/conf.d/default.conf
EXPOSE 80
