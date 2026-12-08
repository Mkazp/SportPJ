# syntax=docker/dockerfile:1.7
FROM rust:1.88-bookworm AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/build/target cargo build --locked --release && cp target/release/marketplace-service /marketplace-service
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates ffmpeg curl && rm -rf /var/lib/apt/lists/* && groupadd --system --gid 10002 marketplace && useradd --system --uid 10002 --gid marketplace marketplace && mkdir -p /media && chown marketplace:marketplace /media
COPY --from=builder /marketplace-service /usr/local/bin/marketplace-service
USER 10002:10002
ENV MEDIA_DIR=/media SERVER_HOST=0.0.0.0 SERVER_PORT=8082
EXPOSE 8082
HEALTHCHECK --interval=30s --timeout=8s --start-period=20s CMD curl -fsS http://127.0.0.1:8082/api/v1/marketplace/health/ready || exit 1
ENTRYPOINT ["/usr/local/bin/marketplace-service"]
