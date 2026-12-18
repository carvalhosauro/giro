FROM oven/bun:1.4.5-alpine AS panel
WORKDIR /app/web
COPY web/ ./
COPY results/ ../results/
RUN bun run build

FROM rust:1.100-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
COPY --from=panel /app/web/index.html web/
COPY --from=panel /app/web/dist/ web/dist/
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/app/target,sharing=locked \
    find crates -name "*.rs" -exec touch {} + && \
    cargo build --locked --release -p giro-sim --features live -p giro-server \
        --bin giro-live --bin giro-server \
    && install -D target/release/giro-live /out/giro-live \
    && install -D target/release/giro-server /out/giro-server

FROM debian:bookworm-slim AS runtime
RUN install -d -o 10001 -g 10001 -m 0700 /data
USER 10001:10001

FROM runtime AS simulator
COPY --from=build /out/giro-live /usr/local/bin/giro-live
ENTRYPOINT ["giro-live"]

FROM runtime AS server
COPY --from=build /out/giro-server /usr/local/bin/giro-server
ENTRYPOINT ["giro-server"]
