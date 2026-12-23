# syntax=docker/dockerfile:1

FROM rust:1.99-alpine@sha256:44819b27be4c97b0e4d7203bd2e02c4820f97700211b6a37fb4c246a2de59383 AS build
WORKDIR /build
RUN apk add --no-cache git musl-dev && rustup component add clippy rustfmt
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo fmt --all --check && \
    cargo test --locked --all-targets && \
    cargo clippy --locked --all-targets -- -D warnings && \
    cargo build --locked --release

FROM scratch
ARG VCS_REF
LABEL org.opencontainers.image.source="https://github.com/eq-p99-tools/p99-logger-client" \
      org.opencontainers.image.description="Headless Project 1999 and Project Quarm chat logger" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.revision="$VCS_REF"
COPY --from=build /build/target/release/p99-logger-client /p99-logger-client
USER 65534:65534
ENV USER=nobody
ENTRYPOINT ["/p99-logger-client"]
