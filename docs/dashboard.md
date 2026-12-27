# Dashboard de LabSetup: instalación en Portainer

El dashboard muestra **cómo va la configuración de cada sala**: qué PCs ya pasaron la fase 1, la fase 2 o la
verificación, cuáles tienen errores y cuáles todavía no reportan. Recibe los reportes que envían los PCs al
terminar cada fase y también permite **subir a mano** los registros que quedaron en el pendrive.

Es un solo contenedor Docker (`ghcr.io/benjipro1/labsetup-dashboard`) con una base de datos SQLite y los
registros en un volumen. No necesita base de datos aparte ni nada instalado en la VM, salvo Docker.

## Pantallas

| Pantalla | Para qué |
|---|---|
| **Avance** | Una tarjeta por sala: porcentaje, barra de avance, PCs verificados, en fase 2, en fase 1, con error y sin datos (contra la cantidad de equipos de la sala), técnico, último reporte y la marca **En configuración** si hubo reportes en las últimas 2 horas. Arriba, el resumen de todas las salas: al tocar **Con error** aparece la lista de esos equipos. También tiene la actividad reciente y una búsqueda de salas y equipos. **Descargar configurador** baja el `LabSetup.exe` de la última versión publicada, con la dirección de este dashboard incluida (en el celular no aparece). Se actualiza sola cada 30 segundos. |
| **Sala** | El mapa de la sala (o una tabla) con el estado de cada PC. Al elegir uno se ve qué pasó, dónde está y, si falló, la causa probable y qué hacer. También la lista de números que todavía no reportan y la exportación de la sala. Se actualiza sola cada 30 segundos. |
| **Equipo** | Cada ejecución del PC (fase, resultado, duración, técnico), sus módulos, programas y pasos con mensajes, y el registro (`.log`) para verlo o descargarlo. Si una ejecución tiene varias revisiones (Deep Freeze), se muestra la más alta. |
| **Subir registros** | Se elige la carpeta `logs` del pendrive (o archivos sueltos). Cada archivo se valida y el resultado sale archivo por archivo: nuevo, ya estaba, sin reporte o rechazado (con el motivo). Nunca se duplica nada, así que se puede subir la carpeta completa las veces que haga falta. |
| **Administración** | Solo para administradores: usuarios y roles, equipos, salas, archivos, respaldo e historial de cambios. Ver [Roles](#roles), [Equipos y archivos](#equipos-y-archivos) y [Salas y rondas](#salas-y-rondas). |
| **Exportar** | Excel (`.xlsx`, hojas *Equipos* y *Ejecuciones*) o CSV (con `;` para Excel en español), de todas las salas o de una. |

### Iniciar sesión en LabSetup.exe

Al abrir `LabSetup.exe` por primera vez se puede **iniciar sesión** con la cuenta del dashboard: se abre el navegador,
la persona entra como siempre y vuelve al programa con su perfil listo. Si todavía no tiene [nombre](#nombres), lo
escribe ahí una vez. Cada inicio de sesión queda en el **Historial**.

- **No hay que escribir ninguna dirección** si el programa se bajó con **Descargar configurador**: ya la trae. Reparte ese
  y no el de GitHub.
- Sin internet o sin cuenta se puede escribir solo el nombre.
- Al programa llegan el nombre y el correo, nada más: el token y las claves siguen en el Kit base.

### Distribución de los puestos

Al principio el mapa va por número, en filas de seis. Para que siga la forma real de la sala: **Sala** →
**Editar distribución**.

1. Indica cuántas **filas** hay y cuántos **puestos a la izquierda y a la derecha** del pasillo, mirando hacia la
   pizarra. Si no hay pasillo, deja un lado en 0.
2. Revisa el **orden de los números**. Parte de izquierda a derecha; también puede ir de derecha a izquierda, o de
   ida y vuelta (una fila hacia un lado y la siguiente hacia el otro).
3. Si en un puesto no hay equipo, tócalo en el mapa: queda vacío y los números siguen en el próximo.
4. **Guardar**. Si no caben todos los equipos de la sala, avisa cuántos puestos faltan.

Se guarda en la base de datos del dashboard y la puede cambiar cualquiera que entre a las páginas. Todavía no se
pueden armar salas con dos pasillos, con mesas en U ni con números que avanzan por columna.

## Roles

| Rol | Qué puede hacer |
|---|---|
| **Operador** | Ver las salas y los equipos, subir registros, exportar y editar la distribución de las salas. |
| **Administrador** | Todo lo del Operador, más la página **Administración**: usuarios, equipos, salas, archivos, respaldo e historial de cambios. |

Los roles usan el correo con que cada persona entra por Cloudflare Access:

1. Pon tu correo en la variable `LABSETUP_ADMINS` del stack (varios, separados por coma) y vuelve a desplegar.
2. Entra al dashboard: en el menú aparece **Administración**.
3. Los demás aparecen en **Usuarios** la primera vez que entran, como Operador (o al agregarlos ahí). Ahí les cambias el rol.

Conviene saber:

- Los correos de `LABSETUP_ADMINS` siempre son administradores y no se pueden cambiar ni bloquear desde el panel.
  Si algo sale mal, esa variable te devuelve el acceso.
- Siempre queda al menos un administrador.
- Una persona bloqueada no ve ninguna página. Si ya no trabaja ahí, quítala también de la política `Personas` de
  Cloudflare, que es la que decide quién puede entrar.
- Los PCs no se ven afectados: envían sus reportes con su token.
- Sin `LABSETUP_ADMINS`, nadie ve el panel y todos trabajan como Operador.
- En el modo **red interna** todos entran con la misma cuenta, así que los roles no separan a las personas. Si
  pones ese usuario en `LABSETUP_ADMINS`, todos los que la usan verán el panel.

### Nombres

Cloudflare Access le entrega al dashboard el correo, no el nombre. Los nombres se escriben en **Administración** →
**Usuarios**, una vez por persona, y aparecen en el dashboard, en el Historial, en `LabSetup.exe` y en los reportes de los
pendrives que prepare desde entonces. Con **Agregar persona** se deja listo antes de que entre; no le da acceso: su
correo también tiene que estar en la política de Cloudflare.

## Equipos y archivos

Dos secciones de **Administración**:

**Equipos** muestra todos los PCs con reportes, con su serie, su versión de LabSetup y su técnico.

- **Alertas.** Avisa cuando *dos PCs usan el mismo nombre* (uno puede tener el número equivocado) y cuando *un mismo
  PC aparece con dos nombres* (el más antiguo suele sobrar). Al corregirlo, la alerta desaparece con el siguiente
  reporte. Si está bien así, **Descartar**: solo vuelve si cambia algo. Se basa en la serie de la BIOS; los PCs que
  no traen una serie útil no generan alertas.
- **Ocultar** saca un equipo de las salas y de lo exportado, por ejemplo `PLANTILLA-PC`. Sus reportes se conservan y
  se puede volver a mostrar. Si tenía un número de la sala, ese número queda como *Sin datos*. Sigue oculto aunque
  envíe reportes nuevos.

**Archivos** muestra los registros (`.log`) guardados y cuánto ocupan.

- Se pueden elegir varios para **descargarlos** en un `.zip` (una carpeta por sala) o **borrarlos**. Un registro
  borrado no se puede recuperar ni volver a subir; el reporte y el estado del equipo no cambian.
- **Guardar los registros** define cuánto duran. Si el plazo nuevo borraría registros en ese momento, dice cuántos y
  pide confirmar. Lo que se elige aquí manda sobre `LABSETUP_RETENCION_DIAS`.

## Salas y rondas

En **Administración** → **Salas**:

- **Agregar sala** muestra en 0% una sala que todavía no empieza, y permite dejar lista su distribución. El número y
  el prefijo deben ser los mismos del configurador: con el primer reporte, la sala toma los datos del pendrive. Mientras
  no tenga reportes se puede **Quitar**.
- **Nueva ronda** es para cuando se vuelve a clonar: la sala parte otra vez en 0%. No se borra nada. Los reportes
  anteriores se ven en la página de cada equipo y en la hoja *Ejecuciones* de lo exportado, y en **Equipos** esos PCs
  aparecen como *Ronda anterior* hasta que vuelven a reportar. Se puede deshacer justo después de iniciarla.
- Un registro de antes de la ronda que se sube más tarde desde el pendrive cuenta para la ronda anterior.

## Los tres modos

El modo se elige con **variables de entorno**, sin recompilar nada:

| Modo | Cómo llegan los reportes | Quién puede ver las páginas | Archivo de Portainer |
|---|---|---|---|
| **Solo pendrive** | Nadie los envía: se suben en *Subir registros*. | Usuario y contraseña del dashboard. | `dashboard/docker-compose.red.yml` sin `LABSETUP_TOKEN` |
| **Red interna** | Los PCs los envían a `http://IP-de-la-VM:8080`. | Usuario y contraseña del dashboard. | `dashboard/docker-compose.red.yml` |
| **Túnel de Cloudflare** | Los PCs los envían a `https://labsetup.tu-dominio` desde cualquier red con internet. | Cloudflare Access: código por correo (OTP) a los correos permitidos. | `dashboard/docker-compose.yml` |

El modo **red interna** solo sirve si la red de las salas llega a la red del servidor. El de **Cloudflare**
funciona aunque no lleguen, porque el servidor sale a internet y Cloudflare hace de puente. Se explica paso a
paso en [cloudflare.md](cloudflare.md).

## Variables de entorno

| Variable | Por defecto | Qué hace |
|---|---|---|
| `LABSETUP_TOKEN` | (vacío) | Token de la API (mínimo 16 caracteres). Es el mismo que va en el **Kit base** del configurador (*Token de la app*). Vacío = la API queda desactivada y solo se suben registros a mano. |
| `LABSETUP_USUARIO`, `LABSETUP_CLAVE` | (vacío) | Usuario y contraseña para ver las páginas. Van juntos. La API no los usa (usa el token). |
| `LABSETUP_SECRETO_SESION` | (al azar) | Firma de la sesión. Si no se pone, al reiniciar el contenedor hay que volver a entrar. |
| `LABSETUP_ACCESO` | `no` | Cloudflare Access: `no`, `validar` (verifica la firma del JWT `Cf-Access-Jwt-Assertion`) o `confiar` (exige la cabecera sin verificarla; solo si el puerto no está publicado). |
| `LABSETUP_CF_EQUIPO` | | Con `validar`: dominio del equipo de Zero Trust, ej. `miequipo.cloudflareaccess.com`. |
| `LABSETUP_CF_AUD` | | Con `validar`: *Application Audience (AUD) Tag* de la aplicación de Access. |
| `LABSETUP_ADMINS` | (vacío) | Correos de los administradores fijos, separados por coma. Ver [Roles](#roles). |
| `LABSETUP_RETENCION_DIAS` | `0` | Días que se guardan los registros (`.log`). `0` = para siempre. Los reportes no se borran. Es el valor inicial: si un administrador elige otro plazo en **Archivos**, manda ese. |
| `LABSETUP_ACTIVA_MIN` | `120` | Minutos sin reportes para que una sala deje de mostrarse "En configuración". |
| `LABSETUP_TITULO` | `LabSetup` | Título de las páginas. |
| `LABSETUP_PROGRAMA` | la última versión en GitHub | De dónde sale el `LabSetup.exe` de **Descargar configurador**: una dirección o un archivo dentro del contenedor. Si no se puede leer, el botón manda a GitHub. |
| `LABSETUP_PUERTO` | `8080` | Puerto dentro del contenedor (no hace falta cambiarlo). |
| `LABSETUP_DATOS` | `/datos` | Carpeta de datos dentro del contenedor (el volumen). |
| `TZ` | `America/Santiago` en los compose | Zona horaria con que se muestran las fechas. |

Para inventar un token o una contraseña larga, en PowerShell:

```powershell
$b = New-Object byte[] 24; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); [Convert]::ToBase64String($b) -replace '[+/=]', ''
```

## Instalar en Portainer

Antes: la imagen la publica la CI de GitHub en `ghcr.io/benjipro1/labsetup-dashboard` (etiquetas `latest`,
la versión, por ejemplo `1.3.0`, `main` y `develop` para probar lo que viene). La primera vez que se publica, GitHub la deja **privada**: el dueño
del repositorio entra a GitHub → su perfil → **Packages** → `labsetup-dashboard` → **Package settings** →
**Change visibility** → **Public**. Así Portainer la descarga sin usuario ni clave.

1. En Portainer: **Stacks** → **Add stack**.
2. Nombre: `labsetup`.
3. **Build method: Repository**.
   - Repository URL: `https://github.com/benjipro1/LabSetup`
   - Repository reference: `refs/heads/main` (o una versión fija, por ejemplo `refs/tags/v1.3.0`).
   - Compose path: `dashboard/docker-compose.red.yml` (red interna o solo pendrive) o
     `dashboard/docker-compose.yml` (túnel de Cloudflare).
4. **Environment variables** → *Add an environment variable* por cada una:
   - Red interna: `LABSETUP_USUARIO`, `LABSETUP_CLAVE`, `LABSETUP_TOKEN` y, si quieres, `LABSETUP_SECRETO_SESION`
     y `LABSETUP_PUERTO_VM` (puerto de la VM, `8080` por defecto).
   - Túnel: `LABSETUP_TOKEN`, `TUNNEL_TOKEN`, `LABSETUP_CF_EQUIPO` y `LABSETUP_CF_AUD` (ver
     [cloudflare.md](cloudflare.md)) y `LABSETUP_ADMINS` con tu correo.
5. **Deploy the stack**.
6. Revisa en **Containers** que `labsetup-dashboard-1` quede *healthy*. En sus **Logs** se ve el modo con que
   arrancó; si falta una variable, el contenedor se detiene y el log dice cuál.
7. Abre el dashboard:
   - red interna: `http://IP-de-la-VM:8080`;
   - túnel: `https://labsetup.tu-dominio`.

### Actualizar

Cuando haya una versión nueva: **Stacks** → `labsetup` → **Pull and redeploy**, con la opción **Re-pull
image** activada. Los datos quedan en el volumen y no se pierden.

Si fijaste una versión (`LABSETUP_VERSION`, por ejemplo `1.3.0`), cámbiala antes del *redeploy*. Sin esa
variable se usa `latest`.

## Configurar los pendrives

En el configurador: **Modo técnico** → **Kit base** → sección **Dashboard**:

| Campo | Red interna | Túnel de Cloudflare |
|---|---|---|
| Dirección | `http://192.0.2.10:8080` (IP de la VM) | `https://labsetup.tu-dominio` |
| Token de la app | el `LABSETUP_TOKEN` | el `LABSETUP_TOKEN` |
| Cloudflare Access ID / secreto | vacíos | *Client ID* y *Client Secret* del token de servicio |

Después, **Preparar pendrive** en cada pendrive. Para comprobarlo en un PC de la sala:

- `PROBAR-CONEXION.bat`: prueba la dirección del pendrive y deja escribir otras. Revisa el nombre (DNS), el
  puerto, el token y Cloudflare Access, y explica qué falta si algo falla.
- `COMPROBAR.bat` (o la opción **[4]** de `INICIAR.bat`): hace lo mismo como parte de la revisión del pendrive.

Si el pendrive todavía tiene la versión anterior, en PowerShell (cambia la dirección):

```powershell
Test-NetConnection 192.0.2.10 -Port 8080
```

```powershell
(Invoke-WebRequest http://192.0.2.10:8080/salud -UseBasicParsing).Content
```

La primera debe decir `TcpTestSucceeded : True` y la segunda `ok`.

## Datos y respaldo

Todo queda en el volumen `labsetup_labsetup-datos` (Portainer le antepone el nombre del stack):

```
/datos/labsetup.db        reportes, distribución de las salas, usuarios e historial (SQLite)
/datos/logs/ab/<sha256>.log   registros, guardados por su hash
```

**Respaldar:** **Administración** → **Archivos** → **Descargar respaldo**. Baja un `.zip` con la base y todos los
registros, sin detener nada. Trae nombres de equipos, series y correos: guárdalo en un lugar seguro. Conviene hacerlo
antes de cada actualización.

**Restaurar** reemplaza todo lo que haya en el dashboard:

1. En Portainer, detén el stack (**Stop this stack**).
2. En la consola de la VM, en una carpeta vacía, descomprime el `.zip` y ejecuta:

   ```sh
   docker run --rm -v labsetup_labsetup-datos:/datos -v "$PWD":/respaldo debian:trixie-slim sh -c \
     'rm -rf /datos/labsetup.db* /datos/logs && cp -a /respaldo/labsetup.db /datos/ && cp -a /respaldo/logs /datos/ && chown -R 10001 /datos'
   ```

3. Vuelve a iniciar el stack.

## API (para referencia)

Formato completo en [formato-datos.md](formato-datos.md).

- `POST /api/v1/reportes` con `Authorization: Bearer <token>` y `{"reporte": {...}, "log": "<base64>"}`:
  - `201` nuevo;
  - `200` ya existe (el mismo reporte otra vez);
  - `409` mismo `runId` + `revision` con otro contenido;
  - `422` reporte no válido o el log no coincide con su `sha256`;
  - `413` más de 10 MB;
  - `401` token incorrecto;
  - `403` API desactivada (sin `LABSETUP_TOKEN`) o Cloudflare Access no aceptó la credencial.
- `GET /api/v1/ping` con el token: `200 {"ok":true,"servicio":"labsetup-dashboard","version":"..."}`.
- `GET /salud`: `ok`, sin autenticación (la usa el *healthcheck* de Docker).

## Desarrollo

No hace falta Rust instalado: todo se compila en Docker.

```powershell
docker build -f dashboard/Dockerfile -t labsetup-dashboard:prueba .
```

```powershell
tools\probar-dashboard.ps1 -Imagen labsetup-dashboard:prueba
```

La primera línea compila y corre las pruebas de Rust (`cargo test`). La segunda levanta contenedores de prueba
y revisa la API, los duplicados, la subida, la exportación y los modos de acceso. La CI hace lo mismo y, si todo
pasa, publica la imagen.

Código en `dashboard/`:

- `src/`: Axum, SQLite (`rusqlite`), plantillas Askama.
- `templates/`: HTML.
- `static/`: htmx, estilos, la letra Inter y los scripts de las páginas. Quedan dentro del binario.
