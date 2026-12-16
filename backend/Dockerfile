# Étape 1 : compilation (les dépendances sont mises en cache séparément du code)
FROM rust:1-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && echo '' > src/lib.rs \
    && cargo build --release --locked && rm -rf src
COPY src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release --locked && mkdir -p /app/data

# Étape 2 : image d'exécution minimale, sans shell ni gestionnaire de paquets
FROM gcr.io/distroless/cc-debian12:nonroot
WORKDIR /app
COPY --from=build /app/target/release/coffre-indexeur /app/coffre-indexeur
COPY --from=build --chown=65532:65532 /app/data /app/data
ENV DATABASE_URL=sqlite:///app/data/indexeur.db \
    LISTEN=0.0.0.0:8080 \
    RUST_LOG=info
EXPOSE 8080
VOLUME ["/app/data"]
USER nonroot
ENTRYPOINT ["/app/coffre-indexeur"]
