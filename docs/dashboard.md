# Dashboard de LabSetup: instalación en Portainer

El dashboard muestra **cómo va la configuración de cada sala**: qué PCs ya pasaron la fase 1, la fase 2 o la
verificación, cuáles tienen errores y cuáles todavía no reportan. Recibe los reportes que envían los PCs al
terminar cada fase y también permite **subir a mano** los registros que quedaron en el pendrive.

Es un solo contenedor Docker (`ghcr.io/benjipro1/labsetup-dashboard`) con una base de datos SQLite y los
registros en un volumen. No necesita base de datos aparte ni nada instalado en la VM, salvo Docker.

## Pantallas

| Pantalla | Para qué |
|---|---|
| **Avance** | Una tarjeta por sala: porcentaje, barra de avance, PCs verificados, en fase 2, en fase 1, con error y sin datos (contra la cantidad de equipos de la sala), técnico, último reporte y la marca **En configuración** si hubo reportes en las últimas 2 horas. Arriba, el resumen de todas las salas: al tocar **Con error** aparece la lista de esos equipos. También tiene la actividad reciente y una búsqueda de salas y equipos. Se actualiza sola cada 30 segundos. |
| **Sala** | El mapa de la sala (o una tabla) con el estado de cada PC. Al elegir uno se ve qué pasó, dónde está y, si falló, la causa probable y qué hacer. También la lista de números que todavía no reportan y la exportación de la sala. Se actualiza sola cada 30 segundos. |
| **Equipo** | Cada ejecución del PC (fase, resultado, duración, técnico), sus módulos, programas y pasos con mensajes, y el registro (`.log`) para verlo o descargarlo. Si una ejecución tiene varias revisiones (Deep Freeze), se muestra la más alta. |
| **Subir registros** | Se elige la carpeta `logs` del pendrive (o archivos sueltos). Cada archivo se valida y el resultado sale archivo por archivo: nuevo, ya estaba, sin reporte o rechazado (con el motivo). Nunca se duplica nada, así que se puede subir la carpeta completa las veces que haga falta. |
| **Configurar** | Crear y editar las salas y los programas que instalan, y preparar los pendrives. Ver [Configurar salas y programas](#configurar-salas-y-programas) y [Preparar un pendrive](#preparar-un-pendrive). |
| **Administración** | Solo para administradores: usuarios y roles, equipos, salas, archivos, respaldo e historial de cambios. Ver [Roles](#roles), [Equipos y archivos](#equipos-y-archivos) y [Salas y rondas](#salas-y-rondas). |
| **Exportar** | Excel (`.xlsx`, hojas *Equipos* y *Ejecuciones*) o CSV (con `;` para Excel en español), de todas las salas o de una. |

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
| **Operador** | Ver las salas y los equipos, subir registros, exportar, editar la distribución, **configurar** salas y programas y preparar pendrives. |
| **Administrador** | Todo lo del Operador, más la página **Administración**: usuarios, equipos, salas, kit base, archivos, respaldo e historial de cambios. |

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
**Usuarios**, una vez por persona, y aparecen en el dashboard y en el Historial. Con **Agregar persona** se deja listo antes de que entre; no le da acceso: su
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

## Quién hizo cada equipo

Al empezar cada fase, el PC pregunta **quién lo está configurando** y hay que marcar un nombre: no propone a nadie, ni al dueño
del pendrive. La lista son las personas de **Usuarios** (menos las bloqueadas) y va en el pendrive: después de agregar a
alguien hay que volver a prepararlo. Mientras tanto, *Otra persona* permite escribir el nombre, que queda en la lista por 12
horas.

- **Administración** → **Trabajo**: por persona, cuántos equipos hizo, en qué salas, cuántas fases terminaron con error y el
  detalle de cada una. Se puede ver por período y por sala.
- En cada sala, quiénes la configuraron; en cada equipo, quién hizo cada fase. Si usó el pendrive de otra persona, también
  sale de quién era.
- El Excel trae las columnas *Técnico* y *Pendrive de*, y una hoja *Por persona*.

Es el nombre que la persona elige: ordena el trabajo, pero no es una firma. No se pide clave.

## Salas y rondas

En **Administración** → **Salas**:

- Las salas se crean en **Configurar**. Desde ese momento aparecen en el inicio en 0% y se puede dejar lista su
  distribución. Cuando empiezan a llegar reportes, el nombre y la cantidad de equipos son los del pendrive.
- **Quitar** solo sale en las que se agregaron a mano antes de la 2.0 y no tienen reportes.
- **Nueva ronda** es para cuando se vuelve a clonar: la sala parte otra vez en 0%. No se borra nada. Los reportes
  anteriores se ven en la página de cada equipo y en la hoja *Ejecuciones* de lo exportado, y en **Equipos** esos PCs
  aparecen como *Ronda anterior* hasta que vuelven a reportar. Se puede deshacer justo después de iniciarla.
- Un registro de antes de la ronda que se sube más tarde desde el pendrive cuenta para la ronda anterior.

## Configurar salas y programas

En **Configurar**, para cualquier persona que entre con su cuenta (los PCs, con su token de servicio, no pueden).

**Salas.** Un asistente de cinco pasos: ubicación, equipos, red y cuentas, qué se instala y resumen. Mientras se responde
se ve cómo se llamarán los equipos.

- Las listas (sede, torre, uso…) y las redes salen del [kit base](#kit-base), y siempre se puede escribir otra.
- Una sala nueva parte con la ubicación, la red, el dominio y las cuentas de la última que creó esa persona. **Duplicar**
  copia también lo que se instala.
- El instalador de Deep Freeze es distinto en cada sala. El paso 4 arma el mensaje para **pedírselo a un administrador de Deep
  Freeze Cloud**, con el grupo de la sala, y explica cómo crearlo a quien sí tiene acceso a esa consola. Al subirlo pide
  confirmar que es de esa sala y lo guarda como `DeepFreeze_Sala-<número>.exe`: de la consola baja con el mismo nombre para
  todas, y el archivo no dice de qué grupo es. Si dos salas tienen el mismo, la lista de salas lo avisa.
- Se puede guardar aunque falte algo. La lista de salas dice qué falta, con las mismas reglas de `COMPROBAR.bat`.
- El número de una sala no se cambia: se duplica y se elimina la anterior. Eliminar una sala no borra sus reportes.

**Programas.** Se elige el instalador (`.exe` o `.msi`) y el dashboard averigua cómo instalarlo sin ventanas (MSI, Inno Setup,
NSIS, WiX, InstallShield y WinRAR), cómo se llama y qué buscar para comprobarlo. Si no lo reconoce, en cada PC se abre su
asistente. También se puede elegir una **carpeta**: con su instalador, o para copiarla tal cual a los PCs. Un programa que
usa alguna sala no se puede eliminar.

## Kit base

En **Administración** → **Kit base** se carga, una sola vez, lo que usan todas las salas. La página dice qué falta.

| Sección | Qué va |
|---|---|
| **Archivos** | Instalador de NetSupport (`Setup.exe`), `CKSINI.exe`, las plantillas `.ini` de un PC que ya funcione y `Autologon64.exe`. Se eligen uno por uno, o con **Buscar en una carpeta**, que encuentra solo lo que sirve (por ejemplo, en la carpeta `programas` de un pendrive ya preparado). |
| **Redes Wi-Fi** | Nombre y contraseña. |
| **Deep Freeze Cloud** | Opcional: la política, los grupos de los que depende el de cada sala, cómo se llama el grupo de una sala y a quién se le pide el instalador. |
| **Usuarios que inician sesión solos** | `DOMINIO\usuario`, o `.\usuario` si es del propio PC. Sin contraseña, se pide en cada PC. La cuenta para unir los PCs al dominio nunca se guarda. |
| **Claves de Office** | Agrupadas en conjuntos; cada sala usa uno. |
| **Licencia de NetSupport** | Los cuatro datos del bloque *License Sheet*. Se pueden leer desde la hoja `.txt`: el archivo no se sube, solo llena los campos. |
| **Credencial de Cloudflare para los PCs** | *Client ID* y *Client Secret* del token de servicio (ver [cloudflare.md](cloudflare.md)). |
| **Códigos para los nombres** | Sede, ámbito, tipo, torre y uso, con su significado. |

- **Necesita la variable `LABSETUP_LLAVE`.** Sin ella, esta página queda desactivada y el resto del dashboard funciona igual.
- Las claves guardadas **no se pueden volver a ver**: solo reemplazar o quitar. Tampoco salen en el Historial ni en los
  registros del servidor.
- **Archivos grandes:** el navegador los manda en partes de 16 MB, así que el límite de 100 MB por envío de Cloudflare no
  los afecta. Si se corta la conexión, sigue solo. Si se cerró la página, hay que elegir el mismo archivo y continúa donde
  quedó (lo que está a medias se guarda 7 días). Al terminar se comprueba que llegó igual al original.
- **Espacio:** la página muestra lo que ocupan los archivos y lo que queda libre. Si uno no cabe, lo dice antes de subirlo.
  Siempre se dejan 500 MB para la base y los registros.

### La llave

Con `LABSETUP_LLAVE` se cifran las claves y los instaladores (AES-256-GCM). Es un texto al azar de 32 caracteres o más.
Para crearla, en PowerShell:

```powershell
$b = New-Object byte[] 48; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); [Convert]::ToBase64String($b) -replace '[+/=]', ''
```

> **Guárdala también fuera del servidor**, por ejemplo en un administrador de contraseñas, y no la cambies.
>
> - **Si se pierde, lo cifrado no se puede recuperar**: hay que cargar de nuevo las claves y los instaladores. Las salas,
>   los reportes y los usuarios no se pierden.
> - Si se cambia, el dashboard avisa que no es la misma y desactiva el kit base sin borrar nada. Al volver a poner la
>   anterior, todo sigue igual. Si de verdad se perdió, en esa misma página está **empezar de nuevo**.
> - No va en el respaldo. Un respaldo sin su llave sirve para todo, menos para las claves y los instaladores.

El cifrado protege un respaldo o un disco copiado. No protege de quien entra con una cuenta de administrador ni de quien
controla el servidor, porque ahí está la llave.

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
| `LABSETUP_TOKEN` | (vacío) | Token de la API (mínimo 16 caracteres). Es el mismo que va en `config\secretos.json` del pendrive (`dashboard.token`). Vacío = la API queda desactivada y solo se suben registros a mano. |
| `LABSETUP_USUARIO`, `LABSETUP_CLAVE` | (vacío) | Usuario y contraseña para ver las páginas. Van juntos. La API no los usa (usa el token). |
| `LABSETUP_SECRETO_SESION` | (al azar) | Firma de la sesión. Si no se pone, al reiniciar el contenedor hay que volver a entrar. |
| `LABSETUP_ACCESO` | `no` | Cloudflare Access: `no`, `validar` (verifica la firma del JWT `Cf-Access-Jwt-Assertion`) o `confiar` (exige la cabecera sin verificarla; solo si el puerto no está publicado). |
| `LABSETUP_CF_EQUIPO` | | Con `validar`: dominio del equipo de Zero Trust, ej. `miequipo.cloudflareaccess.com`. |
| `LABSETUP_CF_AUD` | | Con `validar`: *Application Audience (AUD) Tag* de la aplicación de Access. |
| `LABSETUP_LLAVE` | (vacío) | Con qué se cifran las claves y los instaladores (mínimo 32 caracteres). Vacío = el kit base queda desactivado. Ver [La llave](#la-llave). |
| `LABSETUP_ADMINS` | (vacío) | Correos de los administradores fijos, separados por coma. Ver [Roles](#roles). |
| `LABSETUP_RETENCION_DIAS` | `0` | Días que se guardan los registros (`.log`). `0` = para siempre. Los reportes no se borran. Es el valor inicial: si un administrador elige otro plazo en **Archivos**, manda ese. |
| `LABSETUP_ACTIVA_MIN` | `120` | Minutos sin reportes para que una sala deje de mostrarse "En configuración". |
| `LABSETUP_TITULO` | `LabSetup` | Título de las páginas. |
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
   - En los dos, para el kit base: `LABSETUP_LLAVE` (ver [La llave](#la-llave)).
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

## Preparar un pendrive

En **Configurar** → **Pendrive** se eligen las salas. Una sala a la que le falta algo no se puede elegir, y dice qué es.

- **Escribir en el pendrive** (Chrome o Edge, en Windows o Mac, con el dashboard en `https`): se elige la raíz del pendrive
  y el navegador copia solo lo que cambió. Después vuelve a leer cada archivo para comprobarlo. Quita las salas y los
  programas que ya no van; los registros (`logs`) y lo demás del pendrive no se tocan. Chrome y Edge no dejan que una página
  escriba algunos tipos de archivo (`.ini`, `.cfg`, `.dll`, accesos directos): esos quedan juntos en `config\aparte.zip` e
  `INICIAR.bat` o `COMPROBAR.bat` los ponen en su lugar la primera vez, sin que haya que hacer nada.
- **Descargar .zip** (cualquier equipo): se descomprime en la raíz del pendrive y queda la carpeta `LabSetup`. La página trae
  la guía paso a paso, y el nombre dice para qué sala es (`LabSetup_Sala-101_SEDWSA01LC01_27-12-2026.zip`). Baja todo cada
  vez. Desde un celular depende de cada equipo si se puede descomprimir en un pendrive.
- Lleva el motor de la misma versión del dashboard, y **solo los programas y las claves de esas salas**. La dirección y el
  token del dashboard se completan solos, con la dirección con que se está viendo la página.
- El pendrive lleva esas claves **en texto plano**, porque los PCs las necesitan. Por eso cada preparación queda en el
  Historial, con quién y qué salas. Después de usar el `.zip`, bórralo.
- Un archivo de más de 4 GB necesita un pendrive en exFAT; la página avisa.
- **NetSupport:** la configuración de una sala nueva la genera el primer PC, con `CKSINI.exe` y la plantilla del kit base, y
  queda en el pendrive para los demás.
- Después de actualizar el dashboard, vuelve a preparar los pendrives para que lleven el motor nuevo.

### Traer lo que ya tienes

Un administrador puede **importar** un pendrive ya preparado (`LabSetup`) o los datos del programa anterior
(`LabSetup-datos`): **Administración** → **Kit base** → **Importa su carpeta**. Se elige qué traer; lo que ya existe viene sin
marcar. La carpeta de la versión más antigua (`papuconfiguracion`) se convierte antes con el `LabSetup.exe` de la
[versión 1.5.0](https://github.com/benjipro1/LabSetup/releases/tag/v1.5.0).

### Conexión de los PCs con el dashboard

El pendrive lleva estos datos en `config\secretos.json`, sección `dashboard`:

| Campo | Red interna | Túnel de Cloudflare |
|---|---|---|
| `url` | `http://192.0.2.10:8080` (IP de la VM) | `https://labsetup.tu-dominio` |
| `token` | el `LABSETUP_TOKEN` | el `LABSETUP_TOKEN` |
| `cfAccessClientId` / `cfAccessClientSecret` | vacíos | *Client ID* y *Client Secret* del token de servicio |

Para comprobarlo en un PC de la sala:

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
/datos/labsetup.db        reportes, salas, usuarios, historial y claves cifradas (SQLite)
/datos/logs/ab/<sha256>.log   registros, guardados por su hash
/datos/archivos/          instaladores del pendrive, cifrados
```

**Respaldar:** **Administración** → **Archivos** → **Descargar respaldo**. Baja un `.zip` con la base y todos los
registros, sin detener nada. Trae nombres de equipos, series y correos: guárdalo en un lugar seguro. Conviene hacerlo
antes de cada actualización.

- Las claves van en la base, cifradas. Para usarlas al restaurar hace falta la misma `LABSETUP_LLAVE`, que **no va en el
  respaldo**.
- Los instaladores no van, por su tamaño. Con **descargar con los instaladores** se incluyen, también cifrados. Si se
  restaura sin ellos, el kit base muestra cuáles hay que subir de nuevo.

**Restaurar** reemplaza todo lo que haya en el dashboard:

1. En Portainer, detén el stack (**Stop this stack**).
2. En la consola de la VM, en una carpeta vacía, descomprime el `.zip` y ejecuta:

   ```sh
   docker run --rm -v labsetup_labsetup-datos:/datos -v "$PWD":/respaldo debian:trixie-slim sh -c \
     'rm -rf /datos/labsetup.db* /datos/logs && cp -a /respaldo/labsetup.db /datos/ && cp -a /respaldo/logs /datos/ && if [ -d /respaldo/archivos ]; then rm -rf /datos/archivos && cp -a /respaldo/archivos /datos/; fi && chown -R 10001 /datos'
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
