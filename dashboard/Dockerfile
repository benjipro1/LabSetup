# syntax=docker/dockerfile:1
# Imagen del dashboard de LabSetup. Se construye desde la RAIZ del repositorio (las pruebas usan ejemplos/):
#   docker build -f dashboard/Dockerfile -t labsetup-dashboard .
# La CI la publica en ghcr.io/benjipro1/labsetup-dashboard. Variables de entorno: docs/dashboard.md.

FROM rust:1-slim-trixie AS compilar
WORKDIR /src/dashboard
# 1) Dependencias (capa en cache mientras no cambie Cargo.lock)
COPY dashboard/Cargo.toml dashboard/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs \
 && cargo build --release --locked \
 && rm -rf src
# 2) El dashboard: pruebas y compilacion
COPY ejemplos/reporte.ejemplo.json /src/ejemplos/reporte.ejemplo.json
COPY dashboard/src src
COPY dashboard/templates templates
COPY dashboard/static static
RUN touch src/main.rs \
 && cargo test --release --locked \
 && cargo build --release --locked

FROM debian:trixie-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends tzdata ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --no-create-home labsetup \
 && mkdir /datos && chown labsetup /datos
COPY --from=compilar /src/dashboard/target/release/labsetup-dashboard /usr/local/bin/labsetup-dashboard
LABEL org.opencontainers.image.title="LabSetup dashboard" \
      org.opencontainers.image.description="Avance de la configuracion de salas de computacion (LabSetup)" \
      org.opencontainers.image.source="https://github.com/benjipro1/LabSetup" \
      org.opencontainers.image.licenses="MIT"
ENV LABSETUP_DATOS=/datos LABSETUP_PUERTO=8080
USER labsetup
VOLUME /datos
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=10s --start-period=10s CMD ["labsetup-dashboard", "--salud"]
ENTRYPOINT ["labsetup-dashboard"]
