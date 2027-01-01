# The Rust server (bunkerli-server/): one binary that also carries the HEALTHCHECK probe
# (`--healthcheck`) and the operator commands (`ops ...`).
FROM rust:1.94-bookworm AS build
WORKDIR /src/bunkerli-server
COPY bunkerli-server/ ./
# Built from the crate's own directory so its .cargo/config.toml (SQLite flags) applies.
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
WORKDIR /app
COPY --from=build /src/bunkerli-server/target/release/bunkerli-server /app/bunkerli-server

ENV BUNKERLI_ENVIRONMENT=Production
ENV BUNKERLI_LISTEN=0.0.0.0:8080
# One volume when run on its own; the compose file gives the blobs their own.
ENV BUNKERLI_STORAGE_ROOT=/var/lib/bunkerli
ENV BUNKERLI_BLOB_ROOT=/var/lib/bunkerli
# Owned by the server's user, so a new named volume is writable without a chown.
RUN mkdir -p /var/lib/bunkerli /var/lib/bunkerli-blob && chown 1654:1654 /var/lib/bunkerli /var/lib/bunkerli-blob
VOLUME /var/lib/bunkerli
USER 1654:1654

EXPOSE 8080
HEALTHCHECK --interval=60s --timeout=10s --start-period=20s --retries=3 \
  CMD ["/app/bunkerli-server", "--healthcheck"]
ENTRYPOINT ["/app/bunkerli-server"]
