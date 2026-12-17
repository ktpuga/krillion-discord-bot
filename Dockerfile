FROM rust:1-bookworm AS backend
WORKDIR /src
COPY Cargo.* ./
COPY crates/ ./crates/
RUN cargo build --release -p krillion-server -p krillion-content

FROM debian:bookworm-slim
WORKDIR /app
RUN mkdir -p /data && chown 10001:10001 /data
COPY --from=backend /src/target/release/krillion-server /src/target/release/krillion-content /usr/local/bin/
ENV APP_ENV=production DEV_AUTH=false BIND_ADDR=0.0.0.0:3000 DATABASE_URL=sqlite:///data/dive.db
USER 10001:10001
EXPOSE 3000
CMD ["krillion-server"]
