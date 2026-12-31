# Cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones siguen
[SemVer](https://semver.org/lang/es/). El motor y el dashboard comparten número de versión.

## [2.2.1] - 2026-12-31

El motor no cambia: los pendrives preparados con la 2.1.0 o la 2.2.0 siguen al día.

### Corregido
- **Dashboard, credencial de Cloudflare:** rechazaba los *Client Secret* creados desde agosto de 2026, que empiezan con `cfast_`,
  con el mensaje "no está completo". Los anteriores siguen sirviendo.

## [2.2.0] - 2026-12-27

El motor no cambia: los pendrives preparados con la 2.1.0 siguen al día.

### Agregado
- **Dashboard, Deep Freeze:** al crear una sala, arma el mensaje para pedirle el instalador a un administrador de Deep Freeze
  Cloud, con el grupo, el área y la política de esa sala. También explica cómo crearlo a quien tiene acceso. Los datos de la
  consola se escriben una vez en *Administración* → *Kit base*.
- **Dashboard, instalador equivocado:** al subirlo pide confirmar que es de esa sala, lo guarda con su número y avisa si es el
  mismo de otra sala.

## [2.1.0] - 2026-12-27

Hay que volver a preparar los pendrives para que pregunten quién configura.

### Agregado
- **Motor, quién configura:** al empezar cada fase pregunta quién está configurando el equipo, con la lista de personas del
  dashboard. No supone a nadie: hay que marcar un nombre. También se puede escribir otro.
- **Dashboard, *Administración* → *Trabajo*:** cuántos equipos hizo cada persona, en qué salas y con qué resultado, por período
  y por sala. Cada sala dice quiénes la configuraron, y cada equipo, quién hizo cada fase y de quién era el pendrive.
- **Excel:** columna *Pendrive de* y hoja *Por persona*.

## [2.0.0] - 2026-12-27

Todo se hace desde el dashboard: crear las salas, subir los programas y preparar los pendrives, sin instalar nada y sin
`LabSetup.exe` (el de la 1.5.0 sigue en Releases). Los pendrives que ya están listos siguen funcionando.

Al actualizar: agregar la variable `LABSETUP_LLAVE` (ver *La llave* en `docs/dashboard.md`) y traer las salas que ya existen
en *Administración* → *Kit base* → *Importa su carpeta*.

### Agregado
- **Dashboard, preparar pendrives:** en *Configurar* → *Pendrive* se eligen las salas y se escribe directo en el pendrive desde
  Chrome o Edge (copia solo lo que cambió y comprueba cada archivo; los tipos que el navegador no deja escribir van en un
  `.zip` pequeño que el motor abre solo) o se baja un `.zip` desde cualquier equipo, con una guía paso a paso y un nombre que
  dice para qué sala es. Lleva solo los programas y las claves de esas salas, y cada preparación queda en el Historial.
- **Dashboard, importar:** trae las salas, los programas y las claves de un pendrive ya preparado o de `LabSetup-datos`.
- **Dashboard, salas:** en *Configurar* → *Salas* se crean y editan con un asistente de cinco pasos, también desde el celular,
  con vista previa de los nombres de los equipos. La lista dice qué le falta a cada una. Lo usan los operadores.
- **Dashboard, programas:** en *Configurar* → *Programas* se sube un instalador o una carpeta completa. Detecta cómo instalarlo
  sin ventanas y cómo comprobar que quedó.
- **Dashboard, kit base:** en *Administración* → *Kit base* se cargan una vez los archivos de NetSupport y Autologon, la
  licencia, las claves de Office, las redes Wi-Fi, los usuarios que inician sesión solos, la credencial de Cloudflare para
  los PCs y los códigos de los nombres. La página dice qué falta.
- **Dashboard, cifrado:** las claves y los instaladores se guardan cifrados con la variable nueva `LABSETUP_LLAVE`. Sin ella,
  el kit base queda desactivado y lo demás funciona igual. Si se pierde, hay que cargarlos de nuevo. Las claves guardadas
  no se vuelven a mostrar.
- **Motor, NetSupport:** si la sala no trae sus `.ini`, el primer PC los genera y los guarda en el pendrive para los demás.
  Antes comprueba que `CKSINI.exe` sirva para esa plantilla, y si no, lo dice en vez de dejar mal el PC.
- **Dashboard, archivos grandes:** se suben por partes, así que pueden pesar más de 100 MB detrás de Cloudflare. Si se corta,
  sigue donde quedó, y al terminar se comprueba que llegó igual. Avisa antes si no cabe en el servidor.

### Cambiado
- **Dashboard, *Administración* → *Salas*:** ya no tiene *Agregar sala*. Las salas creadas en *Configurar* aparecen solas en 0%.
- **Respaldo:** incluye las claves cifradas (nunca la llave) y, si se pide, los instaladores.
- **Motor:** los mensajes ya no mandan a usar `LabSetup.exe`.

### Quitado
- **`LabSetup.exe`** y todo lo que dependía de él: *Descargar configurador*, el inicio de sesión del programa y
  `LABSETUP_PROGRAMA`. Los nombres de las personas en *Usuarios* se mantienen.

## [1.5.0] - 2026-12-26

El motor no cambia: los pendrives preparados con la 1.4.1 siguen al día.

### Agregado
- **Configurador, iniciar sesión:** la primera vez se puede entrar con la cuenta del dashboard. Se abre el navegador, se
  entra como siempre (Cloudflare Access o usuario y contraseña) y el perfil queda listo con el nombre y el correo. Es
  un solo botón: no hay que escribir ninguna dirección si el programa se bajó desde el dashboard. Necesita un dashboard
  con esta versión.
- **Dashboard, nombres:** en *Administración* → *Usuarios* se escribe el nombre de cada persona, también antes de que
  entre. Reemplaza al correo en el dashboard y en el Historial, y es el que recibe `LabSetup.exe`.
- **Dashboard:** página para confirmar el inicio de sesión de `LabSetup.exe`. Queda anotado en el Historial.

### Cambiado
- **Dashboard, *Descargar configurador*:** ahora lo entrega el propio dashboard, con su dirección incluida, así que los PCs
  no necesitan llegar a GitHub. `LABSETUP_PROGRAMA` permite usar otro origen.
- **Configurador, bienvenida:** ya no pide los datos de las salas al comienzo; se responden al crear cada una. Quien
  tenga salas parecidas puede guardar valores para las nuevas en *Cambiar de técnico* → *Editar*.

## [1.4.1] - 2026-12-23

Corrección del motor: hay que volver a preparar los pendrives con este `LabSetup.exe`.

### Corregido
- **Motor, cortes:** si el registro de una ejecución cortada está ocupado (por ejemplo, el antivirus lo está
  revisando), el motor insiste unos segundos y reporta el corte igual. Antes se perdía sin avisar. También insiste al
  archivar el registro y al preparar el reporte.

## [1.4.0] - 2026-12-23

El configurador y el motor no cambian: solo llevan el mismo número de versión. Los pendrives preparados con la 1.3.1
siguen al día.

### Agregado
- **Dashboard, inicio:** botón *Descargar configurador*, que baja el `LabSetup.exe` de la última versión publicada.

## [1.3.1] - 2026-12-23

Correcciones del motor, encontradas al simular una sala completa. **Hay que volver a preparar los pendrives** con este
`LabSetup.exe`. Si usaste antes un dashboard con Cloudflare Access o detrás de un filtro web, sube una vez la carpeta
`logs` de cada pendrive en *Subir registros*: ahí están los reportes que pudieron perderse, y lo que ya estaba no se
duplica.

### Corregido
- **Motor, envío de reportes:** un reporte solo cuenta como enviado si contesta el dashboard. Antes bastaba cualquier
  respuesta 200, también el inicio de sesión de Cloudflare Access (por ejemplo, con el token de servicio vencido) o la
  página de un filtro web, y el PC no aparecía en el dashboard. Ahora queda pendiente y dice qué revisar.
- **Motor, reportes pendientes:** la primera revisión de una fase 2 hecha sin red ya no se rechaza al enviarla después.
- **Motor, reportes rechazados:** el archivo `.motivo.txt` ahora trae el motivo; salía vacío.
- **Motor, Deep Freeze:** si se instala al reintentar, el PC termina bien, con un aviso, y no *Con error*. Si falla
  siempre, cuenta como un solo error y el reporte dice en qué paso.
- **Motor, menú:** un PC que ya tiene su nombre pero no está en el dominio sugiere la fase 1, no la 2.
- **Motor y dashboard, qué hacer:** un error de credenciales ya no se explica como problema de red, y el de "acceso de
  invitados" se reconoce aunque mencione la red.

### Agregado
- `tools/simular-sala.ps1`: pasa 13 PCs ficticios por las 3 fases con el motor real y revisa que cada reporte dado por
  enviado haya llegado. La CI la corre en cada cambio.

## [1.3.0] - 2026-12-23

El dashboard cambia de cara y suma un panel de administración. El configurador y el motor no cambian: solo llevan el
mismo número de versión. Los pendrives con la 1.2.0 siguen funcionando con este dashboard.

### Agregado
- **Dashboard, distribución de los puestos:** cada sala tiene un mapa y se le puede dar la forma real con
  *Editar distribución*: filas, puestos a cada lado del pasillo, orden de los números y puestos vacíos. Se
  guarda en el dashboard, así que no hay que tocar los pendrives. Al elegir un equipo dice su fila y su puesto.
- **Dashboard, errores:** la cifra *Con error* del inicio abre la lista de esos equipos. Cada uno muestra la
  causa probable y qué hacer, con los mismos textos del motor.
- **Dashboard, inicio:** resumen de todas las salas, actividad reciente y búsqueda de salas y equipos.
- **Dashboard:** modo claro y oscuro.
- **Dashboard, roles:** *Operador* (todo lo que ya se podía hacer) y *Administrador* (además, el panel
  **Administración**):
  - **Usuarios:** quién ha entrado y cuándo, cambiarle el rol o bloquearlo.
  - **Equipos:** todos los PCs con su serie y su versión de LabSetup. Avisa si dos PCs usan el mismo nombre o si
    un mismo PC aparece con dos, y permite ocultar los que no corresponden.
  - **Archivos:** buscar los registros, descargar varios en un `.zip`, borrarlos y elegir cuánto se guardan.
  - **Salas:** agregar las que todavía no empiezan, para verlas en 0%, e iniciar una **ronda nueva** al volver a
    clonar. La ronda anterior se conserva.
  - **Respaldo:** descargar la base y los registros en un `.zip`, sin detener el dashboard.
  - **Historial:** quién cambió qué.
  - `LABSETUP_ADMINS`: correos que siempre son administradores. Sin ella nadie ve el panel y todo sigue igual.

### Cambiado
- **Dashboard:** diseño nuevo en todas las páginas, también para el celular. Las salas del inicio son tarjetas
  con su porcentaje, su barra y sus cifras.
- La página de una sala se actualiza sola cada 30 segundos, igual que el inicio.
- Ya no usa Pico.css. La letra Inter (licencia OFL) va incluida: no se pide nada a internet.
- El plazo para guardar los registros se elige en el panel. `LABSETUP_RETENCION_DIAS` queda como valor inicial.

## [1.2.0] - 2026-12-13

El dashboard: el avance de cada sala en una página, con los reportes que envían los PCs o que se suben desde
el pendrive.

### Agregado
- **Dashboard** (`dashboard/`, Rust: Axum, SQLite, Askama, htmx y Pico.css en un solo binario):
  - **Avance por sala:** PCs con la fase 1 lista, con la fase 2 lista, verificados, con error y sin datos,
    contra la cantidad de equipos de la sala. Muestra el técnico, la última actividad y la marca
    "En configuración", y se actualiza solo.
  - **Detalle de sala y de PC:** ejecuciones, pasos, módulos y programas. El registro se puede ver o
    descargar.
  - **Subir registros:** la carpeta `logs` del pendrive o archivos sueltos. Da un resultado por archivo y no
    duplica nada.
  - **Exportar** a Excel (`.xlsx`) y CSV, de una sala o de todas.
  - **API** `POST /api/v1/reportes`:
    - responde `201` si el reporte es nuevo, `200` si ya existe, `409` si llega otro contenido con el mismo
      `runId` y revisión, `422` si no es válido o el log no coincide, y `413` si pesa más de 10 MB;
    - solo agrega: nunca sobrescribe;
    - guarda los logs por `sha256`.
  - **API** `GET /api/v1/ping` para probar la conexión.
  - **Tres modos sin recompilar:** solo pendrive, red interna (usuario y contraseña) y Cloudflare Tunnel +
    Access (verifica el JWT de Access o confía en él).
  - Retención de logs configurable (`LABSETUP_RETENCION_DIAS`; por defecto no se borra nada).
- **Imagen Docker** `ghcr.io/benjipro1/labsetup-dashboard`:
  - La CI la construye, corre las pruebas de Rust y de punta a punta (`tools/probar-dashboard.ps1`) y la
    publica (`main`, la versión y `latest`).
  - `dashboard/docker-compose.yml` (con `cloudflared`, sin puertos) y `dashboard/docker-compose.red.yml`
    (red interna), para Portainer.
- **Motor:**
  - `PROBAR-CONEXION.bat` prueba desde un PC de sala si llega al dashboard: DNS, puerto, token y Cloudflare
    Access. Si algo falla, dice qué hacer.
  - `COMPROBAR.bat` y la opción [4] también prueban la conexión si el pendrive tiene la dirección del
    dashboard.
- **Guías:**
  - [docs/dashboard.md](docs/dashboard.md): instalación en Portainer, variables, respaldo y actualización.
  - [docs/cloudflare.md](docs/cloudflare.md): Cloudflare paso a paso para quien no lo ha usado.

## [1.1.0] - 2026-12-13

Pensada para operadores que no son de informática: preguntas simples y lo técnico se hace solo.

### Agregado
- **Asistente de sala en 5 pasos:** Ubicación, Equipos, Red y cuentas, Qué se instala y Resumen.
  - El número de sala (piso + sala), el nombre y la sala de NetSupport (`LAB` + número) se calculan solos.
  - La contraseña del Wi-Fi y las de los usuarios se pueden escribir ahí mismo.
- **Campo Ámbito** en la nomenclatura (`sede + ámbito + tipo + torre + piso + uso + sala`) y listas de códigos
  con su significado (`config/nomenclatura.json`).
- **Kit base:** instalador y plantillas de NetSupport, CKSINI, Autologon, licencia, claves de Office y
  dashboard.
  - Se carga una vez desde la versión anterior, desde otra área de trabajo o desde un pendrive preparado.
  - Si falta algo, Inicio avisa en palabras simples.
- **Modo técnico** (en Acerca de): muestra el kit base y las opciones avanzadas. Sin él, los operadores ven
  solo lo que necesitan.
- **Agregar programa con detección automática:**
  - Detecta MSI, Inno Setup, NSIS, WiX (Burn), InstallShield y WinRAR, y deja puesta la forma de instalarlo
    sin ventanas.
  - Lee el nombre del producto del instalador para comprobar después que quedó instalado.
  - Si no lo reconoce, queda "con asistente".
- **Inicio:** "Traer salas de un pendrive" y "Exportar para un compañero" (carpeta con el `.exe`, las salas,
  los programas y el kit base, sin tu perfil).
- **Deep Freeze:** propone el instalador de la sala si está en Descargas.
- **Opción `--detectar`** y prueba de ida y vuelta del asistente (`LABSETUP_PRUEBA_GUARDAR=1` con
  `--captura`).
- **GitHub Actions:** revisa que no haya datos privados, valida la sintaxis del motor, corre la prueba en seco
  del motor y compila el portable. Con una etiqueta `v*`, publica el `.exe` en Releases.

### Cambiado
- La configuración de NetSupport de cada sala se genera sola al guardar la sala. Ya no existe el botón
  "Generar .ini".
- "Claves" pasa a llamarse "Contraseñas" y tiene solo Wi-Fi y usuarios. Office, la licencia y el dashboard
  están en el kit base.
- Textos con tildes y en lenguaje simple. La revisión dice qué hacer, no el error técnico.
- El configurador guarda siempre el prefijo ya armado en `sala.json`.

## [1.0.0] - 2026-12-11

Primera versión.

### Agregado
- **Motor** (`motor/`, PowerShell 5.1):
  - Fases 1, 2 y 3 guiadas por `sala.json`: red Wi-Fi o cable, dominio opcional y módulos NetSupport, Office
    y Deep Freeze.
  - Programas extra con verificación y acciones por sala.
  - Reportes para el dashboard.
  - `COMPROBAR.bat` y `DIAGNOSTICO.bat`.
- **Configurador** `LabSetup.exe` (C# WinForms, .NET Framework 4.8, portable):
  - Salas, programas, claves y preparar pendrive.
  - Importa la versión anterior y genera los `.ini` de NetSupport con CKSINI.
- **Formato de datos** (`docs/formato-datos.md`) y ejemplos ficticios.
- **`tools/verificar-publico.ps1`:** el hook antes de cada commit bloquea datos privados.
