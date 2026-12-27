# LabSetup

**Configuración de salas de computación después de clonar los equipos.**

LabSetup deja listos los PCs de un laboratorio recién clonado. Hace el nombre del equipo, la red, la unión a
dominio, el inicio de sesión automático, los programas y el congelamiento, siguiendo la configuración de cada
sala. Se usa desde un pendrive, sin instalar nada en los equipos.

Tiene dos partes:

| Parte | Dónde corre | Qué hace |
|---|---|---|
| **Motor** (`INICIAR.bat` + PowerShell) | PC de la sala, desde el pendrive | Aplica la configuración de la sala en 3 fases: red, nombre y dominio → cuentas y programas → verificación. Deja un registro de todo. |
| **Dashboard** (contenedor Docker) | Servidor | Se configuran las salas y se preparan los pendrives. Muestra el avance de cada sala y cómo quedó cada PC. Recibe los reportes de los equipos, permite subir los registros del pendrive y exporta a Excel. |

## Descargar

El dashboard es la imagen Docker `ghcr.io/benjipro1/labsetup-dashboard`. Se instala con Portainer
([docs/dashboard.md](docs/dashboard.md)) y se puede publicar con Cloudflare Tunnel + Access
([docs/cloudflare.md](docs/cloudflare.md)).

## Cómo se usa (resumen)

1. En el **dashboard**, *Configurar*: crear las salas, subir los programas y **preparar el pendrive** (escribiéndolo directo
   desde Chrome o Edge, o en un `.zip`).
2. En cada **PC de la sala**: abrir `INICIAR.bat` desde el pendrive y seguir las fases.
3. En el **Dashboard**: revisar el estado de la sala; si un PC no pudo enviar su reporte, subir sus registros
   desde el pendrive.

La guía completa está en [`docs/`](docs/).

## Estructura del repositorio

```
motor/          lo que corre en el PC de la sala (PowerShell 5.1, ASCII)
dashboard/      servidor de reportes (Rust) + Docker
ejemplos/       configuraciones de ejemplo con datos ficticios
docs/           formato de datos, manuales y despliegue
tools/          utilidades de desarrollo (verificación antes de cada commit)
```

## Compilar

- **Motor:** no se compila. Son scripts de PowerShell 5.1 que van en el pendrive.
- **Pruebas del motor:** `tools\probar-motor.ps1` y `tools\simular-sala.ps1` (una sala ficticia completa).
- **Dashboard:** `docker build -f dashboard/Dockerfile -t labsetup-dashboard:prueba .` (no necesita Rust
  instalado) y `tools\probar-dashboard.ps1` para probarlo. `tools\probar-pendrive.ps1` revisa en Windows un pendrive preparado por él.

## Datos privados

El repositorio **no contiene** datos de ninguna institución. Dominio, redes, cuentas, claves y licencias viven
solo en el dashboard (las claves, cifradas) y en los archivos JSON del pendrive (`secretos.json`, `sala.json`…).
`tools/verificar-publico.ps1` revisa cada commit para que no se cuelen.

## Autor

Hecho por **Benjamin Hidalgo** — [github.com/benjipro1](https://github.com/benjipro1).
Si algo falla o necesitas ayuda, escríbeme por GitHub.

Licencia [MIT](LICENSE).
