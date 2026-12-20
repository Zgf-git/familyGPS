# syntax=docker/dockerfile:1

FROM rust:1.85-bookworm AS builder
WORKDIR /app

# 国内云主机如拉取 crates.io 较慢，可在构建时通过 --build-arg 传入镜像或直接构建
COPY server/Cargo.toml server/Cargo.lock* ./server/
COPY server/src ./server/src

WORKDIR /app/server
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/*

ENV TZ=Asia/Shanghai
WORKDIR /app

COPY --from=builder /app/server/target/release/family-gps-server /app/family-gps-server
COPY web /app/web

RUN mkdir -p /app/data

ENV BIND_ADDR=0.0.0.0:8080
ENV DB_PATH=/app/data/gps.db
ENV WEB_DIR=/app/web

EXPOSE 8080
CMD ["/app/family-gps-server"]
