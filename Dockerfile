# Multi-stage minimal headless viczx-sculpt HTTP microservice (< 5 MB final scratch image)
FROM rust:1.83-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY grammar ./grammar
RUN RUSTFLAGS="--remap-path-prefix=/root=/home -C target-feature=+crt-static" \
    cargo build --locked --profile static-release -p viczx-sculpt-server -p viczx-sculpt-cli

FROM scratch
COPY --from=builder /src/target/static-release/viczx-sculpt-server /viczx-sculpt-server
COPY --from=builder /src/target/static-release/viczx-sculpt /viczx-sculpt
ENV VICZX_SCULPT_BIND=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/viczx-sculpt-server"]
