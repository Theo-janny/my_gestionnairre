# Image de production : compilation en rust:1, puis image minimale qui lance le binaire
# en utilisateur non root. Les migrations (migrations/) sont incluses dans le binaire et
# appliquées à chaque démarrage.
FROM rust:1-trixie AS compilation
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY migrations ./migrations
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked && cp target/release/gestionnaire /gestionnaire

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin gestionnaire
COPY --from=compilation /gestionnaire /usr/local/bin/gestionnaire
USER 10001
ENV TZ=Europe/Paris
ENTRYPOINT ["gestionnaire"]
CMD ["serveur"]
