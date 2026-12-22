# Image pour Render (ou tout hébergeur Docker) : compile le jeu puis ne garde que le programme.
FROM rust:1-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
WORKDIR /app
COPY --from=build /app/target/release/perm /app/perm
# Render fournit la variable PORT ; le programme l'utilise tout seul.
CMD ["/app/perm", "serveur"]
