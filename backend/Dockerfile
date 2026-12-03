FROM rust:1-bookworm AS rust-build

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build
COPY backend/Cargo.toml backend/Cargo.lock /build/
COPY backend/src /build/src/
COPY backend/migrations /build/migrations/

RUN cargo build --release


FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/*

ENV TZ=Asia/Ho_Chi_Minh
ENV RUST_LISTEN_ADDR=0.0.0.0:8000

WORKDIR /app/backend/
COPY ./backend/migrations /app/backend/migrations
COPY --from=rust-build /build/target/release/vistocks-backend /usr/local/bin/vistocks-backend

CMD ["vistocks-backend", "serve"]
