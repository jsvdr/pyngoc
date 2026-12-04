# Two stages: one compiles the static binary, the other only runs it.
FROM rust:1.85-bookworm AS builder

WORKDIR /app

# The lock file is the truth: build exactly the versions that were tested.
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY web/ web/

RUN cargo build --release --locked

# ---- runtime ----
FROM debian:bookworm-slim

ENV HOST=0.0.0.0 \
    PORT=5000

WORKDIR /app

# Upgrade base OS packages so fixed HIGH/CRITICAL CVEs are patched, then
# create a fixed unprivileged user: the process never needs to write anything.
RUN apt-get update \
    && apt-get upgrade -y --no-install-recommends \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 pyngo \
    && useradd --system --uid 10001 --gid pyngo --create-home pyngo

COPY --from=builder --chown=pyngo:pyngo /app/target/release/pyngo /app/pyngo

USER pyngo

EXPOSE 5000

# The binary asks its own /healthz: no curl, no extra package in the image.
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD ["/app/pyngo", "healthcheck"]

ENTRYPOINT ["/app/pyngo"]
CMD ["serve"]
