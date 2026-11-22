# syntax=docker/dockerfile:1.7
FROM rust:1.88-bookworm AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY services/accounts-service/Cargo.toml services/accounts-service/Cargo.toml
COPY services/accounts-service/src services/accounts-service/src
COPY services/accounts-service/migrations services/accounts-service/migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --locked --release -p accounts-service && cp target/release/accounts-service /accounts-service

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 accounts \
    && useradd --system --uid 10001 --gid accounts --no-create-home accounts
COPY --from=builder /accounts-service /usr/local/bin/accounts-service
USER 10001:10001
EXPOSE 8081
ENTRYPOINT ["/usr/local/bin/accounts-service"]

