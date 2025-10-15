FROM rust:1.75-slim as builder

WORKDIR /app/backend

# Install OpenSSL dev libraries
RUN apt-get update && apt-get install -y libssl-dev pkg-config && rm -rf /var/lib/apt/lists/*

# Copy workspace
COPY . ..

# Build the specific binary
RUN cargo build --release --bin api-gateway

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/backend/target/release/api-gateway /usr/local/bin/api-gateway

EXPOSE 8080

CMD ["api-gateway"]
