FROM rust:1-bookworm AS builder

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY vendor/nsh-platform-windows ./vendor/nsh-platform-windows
COPY master/shared ./master/shared
COPY master/m5_rtcloud ./master/m5_rtcloud
COPY master/m1_rtstudio/Cargo.toml ./master/m1_rtstudio/Cargo.toml
COPY master/m2_rtcode/Cargo.toml ./master/m2_rtcode/Cargo.toml
COPY master/m3_rtlink/Cargo.toml ./master/m3_rtlink/Cargo.toml
COPY master/m4_rtscope/Cargo.toml ./master/m4_rtscope/Cargo.toml

RUN mkdir -p master/m1_rtstudio/src master/m2_rtcode/src master/m3_rtlink/src master/m4_rtscope/src \
    && echo "fn main() {}" > master/m1_rtstudio/src/main.rs \
    && echo "" > master/m2_rtcode/src/lib.rs \
    && echo "" > master/m3_rtlink/src/lib.rs \
    && echo "" > master/m4_rtscope/src/lib.rs \
    && cargo build --release -p rtcloud --bin rtcloud

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /src/target/release/rtcloud /usr/local/bin/rtcloud

ENV RTCLOUD_BIND=0.0.0.0:8787
EXPOSE 8787

CMD ["rtcloud"]
