# Formato de datos de LabSetup (versión 1)

Este documento es el **contrato** entre el configurador (que escribe los archivos), el motor (que los lee en
el PC de la sala) y el dashboard (que recibe los reportes). Todos los archivos son JSON en UTF-8 y llevan
`"version": 1`. Si el formato cambia, se sube la versión y se actualizan los tres componentes y `ejemplos/`.

Ejemplos completos y ficticios en [`ejemplos/LabSetup/`](../ejemplos/LabSetup/).

## Estructura en el pendrive

```
<letra>:\LabSetup\
  INICIAR.bat  COMPROBAR.bat  DIAGNOSTICO.bat  LEEME.txt     (desde motor/raiz/ del repositorio)
  motor\                       LabSetup.ps1, Diagnostico.ps1 + modulos\*.ps1
  config\
    tecnico.json               dueño del pendrive (lo escribe "Preparar pendrive")
    secretos.json              claves: redes, cuentas, Office, licencia de NetSupport, dashboard
  programas\
    autologon\Autologon64.exe  herramienta del módulo Autologon
    netsupport\                módulo NetSupport: Setup.exe, CKSINI.exe, plantilla-client32u.ini, plantilla-client32.ini
    <id>\                      programa extra: programa.json + instalador (+ plantillas)
  salas\
    Sala<id>\sala.json
    Sala<id>\archivos\<modulo o programa>\...   archivos propios de la sala (ej. .ini de NetSupport, instalador de Deep Freeze)
  logs\                        lo crea el motor (ver "Registros")
```

Las rutas relativas dentro de los JSON usan `/` y se resuelven así:
- en `sala.json`, desde la carpeta de la sala;
- en `programa.json`, desde la carpeta del programa.

## Área de trabajo del configurador

El configurador guarda sus datos en `LabSetup-datos\`, junto a `LabSetup.exe`, con la misma estructura que el
pendrive (`config\`, `programas\`, `salas\`) más:
- `perfiles\`: un JSON por técnico.
- `ajustes.json`: último técnico, último destino, modo técnico y la dirección del dashboard donde se inició sesión.
- `_papelera\`: salas y programas eliminados.

El **kit base** es la parte técnica que se prepara una vez:
- `programas\netsupport\` y `programas\autologon\`;
- la licencia, las claves de Office y el dashboard dentro de `config\secretos.json`;
- `config\nomenclatura.json`.

## `config/nomenclatura.json`: listas de la nomenclatura

Solo lo usa el configurador. Son los códigos que se ofrecen en el paso 1 de cada sala, con su significado.
Siempre se puede escribir un código nuevo.

```json
{
  "version": 1,
  "sedes":   [ { "codigo": "SE", "nombre": "Sede de ejemplo" } ],
  "ambitos": [ { "codigo": "A", "nombre": "Académico" }, { "codigo": "D", "nombre": "Administrativo" } ],
  "tipos":   [ { "codigo": "WS", "nombre": "Estación de trabajo" } ],
  "torres":  [ { "codigo": "A", "nombre": "Torre A" } ],
  "usos":    [ { "codigo": "SC", "nombre": "Sala de clases" } ]
}
```

## `config/tecnico.json`: perfil del técnico

El configurador guarda los perfiles en su área de trabajo (`LabSetup-datos\perfiles\<nombre>.json`) y copia
al pendrive el de su dueño.

| Campo | Tipo | Descripción |
|---|---|---|
| `nombre` | texto | Nombre del técnico. Sale en los reportes y en el dashboard. |
| `contacto` | texto | Correo o teléfono (opcional). |
| `predeterminados` | objeto | Valores con que se rellena una sala nueva: `nomenclatura`, `red`, `dominio` y `autologon`, con el mismo formato que en `sala.json`. Todo es opcional. |
| `cuenta` | texto | Correo con que inició sesión en el dashboard. No está si el perfil se escribió a mano. |

### Inicio de sesión

`LabSetup.exe` puede tomar el nombre y el correo de la cuenta del dashboard. No recibe contraseñas ni tokens, y se
puede trabajar sin cuenta: el inicio de sesión solo evita escribir el perfil, no protege los datos.

El programa sabe la dirección del dashboard porque viene al final del propio `LabSetup.exe`: **Descargar configurador**
(`GET {dashboard}/descargar/LabSetup.exe`) entrega la última versión publicada y le agrega
`\nLABSETUP-DASHBOARD={dashboard}\n`. Windows ignora lo que va después del programa. Si no viene (se bajó de GitHub), se
usa la última dirección, la del Kit base o la página de descarga que anota Windows; si no hay ninguna, se pregunta.

1. El programa espera en `127.0.0.1:<puerto>` y abre el navegador en
   `{dashboard}/conectar?puerto=<puerto>&estado=<32 caracteres al azar>`.
2. El dashboard ya sabe quién es (Cloudflare Access o usuario y contraseña). La persona
   confirma (y escribe su nombre si el dashboard no lo tiene).
3. El navegador vuelve a `http://127.0.0.1:<puerto>/cuenta?estado=…&nombre=…&correo=…`. El programa solo acepta el
   `estado` que inventó. `correo` va vacío si el dashboard no distingue personas.
4. El programa guarda el perfil y manda al navegador a `{dashboard}/conectar/listo`.

## `salas/Sala<id>/sala.json`: una sala

| Campo | Tipo | Descripción |
|---|---|---|
| `id` | texto | Identificador de la sala, único en el pendrive (ej. `"101"`). Da el nombre a la carpeta `Sala<id>`. Solo letras, números y `-`. |
| `nombre` | texto | Nombre visible (ej. `"Laboratorio 101"`). |
| `configuradaPor` | texto | Técnico que creó o editó la sala por última vez. |
| `actualizada` | fecha ISO 8601 | Última modificación. |
| `nomenclatura` | objeto | Ver abajo. |
| `red` | objeto | `{"tipo":"wifi","ssid":"LAB_WIFI"}` o `{"tipo":"cable"}`. La clave del Wi-Fi está en `secretos.redes[ssid]`. |
| `dominio` | objeto | `{"unir":true,"fqdn":"ejemplo.local","netbios":"EJEMPLO","ou":""}`. Con `unir:false` la fase 1 solo cambia el nombre. `ou` vacío = contenedor por defecto. |
| `autologon` | objeto | `{"alumno":"EJEMPLO\\lab-alumno","profesor":"EJEMPLO\\lab-docente"}`. Si una cuenta está vacía o falta, ese tipo de equipo queda sin inicio automático. Las claves están en `secretos.cuentas`. Una cuenta local se escribe `".\\usuario"`. |
| `modulos` | objeto | Módulos integrados (ver abajo). Un módulo ausente cuenta como inactivo. |
| `programas` | lista | Programas extra: `[{"id":"7zip","aplicaA":"todos"}]`. `aplicaA` puede ser `todos`, `alumnos` o `profesor`. Se instalan en ese orden. |

### `nomenclatura`

El nombre del equipo es `prefijo` + número de equipo con `digitosEquipo` dígitos. Ejemplo: prefijo
`SEDWSA01LC01` + equipo `05` = `SEDWSA01LC0105`.

| Campo | Ejemplo | Descripción |
|---|---|---|
| `sede` | `SE` | Código de la sede. |
| `ambito` | `D` | Ámbito (opcional), por ejemplo académico o administrativo. |
| `tipo` | `WS` | Tipo de equipo (WS = workstation). |
| `torre` | `A` | Torre o edificio. |
| `piso` | `01` | Piso. |
| `uso` | `LC` | Código del uso del espacio (sala de clases, laboratorio…). |
| `codigoSala` | `01` | Código de la sala dentro del piso. |
| `prefijo` | `SEDWSA01LC01` | Se calcula como `sede+ambito+tipo+torre+piso+uso+codigoSala`. Se puede escribir a mano: si existe, **manda el prefijo**. El configurador lo guarda siempre. |
| `digitosEquipo` | `2` | Cantidad de dígitos del número de equipo. |
| `numeroProfesor` | `"00"` | Número del PC del profesor (texto con `digitosEquipo` dígitos). Vacío = la sala no tiene PC de profesor. |
| `cantidadEquipos` | `30` | Equipos de alumnos esperados (1..cantidad). El motor no acepta números mayores; el dashboard lo usa para el avance. |

Reglas que valida el configurador:
- `prefijo` + número ≤ **15 caracteres** (límite de NetBIOS), solo `A-Z`, `0-9` y `-`.
- El prefijo de una sala no puede ser el comienzo del prefijo de otra del mismo pendrive, para que el motor
  deduzca la sala sin ambigüedad.

### `modulos`

```json
"netsupport": { "activo": true, "roomSpec": "LAB101", "tutorEnProfesor": true },
"office":     { "activo": true, "claves": "office-2024", "productosSinClave": ["VisioPro2024Volume"] },
"deepfreeze": { "activo": true, "instalador": "archivos/deepfreeze/DFCloud_Sala101.exe", "enProfesor": false }
```

- **netsupport**
  - Alumnos: instala el componente Student y copia `archivos/netsupport/client32u.ini` y `client32.ini` de
    la sala. El configurador los genera con CKSINI a partir de las plantillas.
  - Profesor (si `tutorEnProfesor`): instala el componente Tutor.
  - La licencia está en `secretos.netsupport`.
- **office**
  - Instala y activa las claves del conjunto `secretos.office[claves]` con `ospp.vbs`.
  - `productosSinClave`: productos de la imagen que no tienen clave; quedar sin activar es aviso, no error.
- **deepfreeze**
  - Último paso: ejecuta el instalador de la sala y el equipo se reinicia solo.
  - `enProfesor:false` = el PC del profesor queda sin Deep Freeze.

## `programas/<id>/programa.json`: programa extra

| Campo | Tipo | Descripción |
|---|---|---|
| `id` | texto | Igual al nombre de la carpeta. Solo minúsculas, números y `-`. |
| `nombre` | texto | Nombre visible (ej. `"7-Zip 24.08"`). |
| `tipo` | texto | `msi`, `exe-silencioso`, `asistente`, `copiar` o `comando`. |
| `instalador` | ruta | `.msi` o `.exe` relativo a la carpeta del programa. En `copiar`, la carpeta que se copia. |
| `argumentos` | texto | Argumentos extra. En `msi` se agregan a `/i <msi> /qn /norestart`; en `exe-silencioso` y `comando` son todos los argumentos. Admite comodines. |
| `codigosOk` | lista de números | Códigos de salida válidos. Por defecto `[0, 3010, 1641]`. |
| `tiempoMaximoMin` | número | Minutos de espera antes de darlo por colgado. Por defecto `20`. |
| `destino` | ruta | Solo `copiar`: carpeta de destino en el PC. Admite comodines. |
| `accesoDirecto` | objeto | Solo `copiar` (opcional): `{"nombre":"Mi programa","ejecutable":"programa.exe"}`, en el Escritorio público. |
| `verificar` | objeto | Cómo saber si quedó instalado (también lo usa la fase 3). Ver abajo. |
| `acciones` | lista | Pasos después de instalar, en orden. Ver abajo. |

`verificar`:
- `{"tipo":"archivo","valor":"C:\\Program Files\\7-Zip\\7z.exe"}`: existe el archivo (admite variables
  `%ProgramFiles%`).
- `{"tipo":"desinstalar","valor":"7-Zip"}`: hay una entrada en Programas cuyo nombre contiene el texto.
- `{"tipo":"ninguno"}`: solo se mira el código de salida.

Si antes de instalar la verificación ya da positivo, el programa se considera instalado y solo se ejecutan las
`acciones`.

### `acciones`

| `tipo` | Campos | Qué hace |
|---|---|---|
| `copiar-por-sala` | `archivo`, `destino` | Copia `salas/Sala<id>/archivos/<programa>/<archivo>` al `destino`. Si la sala no tiene ese archivo, es error. |
| `plantilla` | `origen`, `destino` | Lee `origen` (relativo a la carpeta del programa), reemplaza los comodines y lo escribe en `destino` con la misma codificación. |
| `copiar` | `origen`, `destino` | Copia un archivo o una carpeta del programa tal cual. |
| `registro` | `ruta`, `nombre`, `valor`, `tipoValor` | Crea o actualiza un valor del registro (`tipoValor`: `String`, `DWord`, `ExpandString`, `MultiString`). Admite comodines en `valor`. |
| `comando` | `ejecutable`, `argumentos`, `codigosOk` | Ejecuta un comando (oculto) y espera. |
| `servicio` | `nombre`, `accion` | `detener`, `iniciar`, `automatico` o `manual`. Ojo: iniciar servicios de control remoto desde el script puede hacer que el EDR corte el proceso; es preferible `automatico` y dejar que arranque con el reinicio. |

Todas las acciones aceptan `"aplicaA"` (`todos`, `alumnos`, `profesor`) para limitarlas a un tipo de equipo.

### Comodines

Valen en `argumentos`, `destino`, acciones y plantillas:

| Comodín | Valor (ejemplo) |
|---|---|
| `{SALA}` | id de la sala (`101`) |
| `{SALA_NOMBRE}` | nombre de la sala (`Laboratorio 101`) |
| `{EQUIPO}` | número del equipo (`05`) |
| `{NOMBRE}` | nombre del PC (`SEDWSA01LC0105`) |
| `{PREFIJO}` | prefijo de la sala (`SEDWSA01LC01`) |
| `{TIPO_EQUIPO}` | `alumno` o `profesor` |
| `{TECNICO}` | dueño del pendrive |
| `{DOMINIO}` | FQDN del dominio (vacío si no se une) |
| `{PROGRAMA}` | carpeta del programa en el pendrive |
| `{SALA_DIR}` | carpeta de la sala en el pendrive |

Las variables de entorno de Windows (`%ProgramFiles%`, `%PUBLIC%`…) también se expanden.

## `config/secretos.json`: claves

Va **en texto plano**: el pendrive debe tratarse como una llave. Nunca se versiona.

```json
{
  "version": 1,
  "redes":    { "LAB_WIFI": "clave-wifi" },
  "cuentas":  { "EJEMPLO\\lab-alumno": "clave", "EJEMPLO\\lab-docente": "" },
  "office":   { "office-2024": [ { "nombre": "ProPlus 2024", "clave": "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX" } ] },
  "netsupport": { "licenciatario": "", "serie": "", "maxClientes": "", "codigoAutorizacion": "" },
  "dashboard":  { "url": "https://labsetup.ejemplo.cl", "token": "", "cfAccessClientId": "", "cfAccessClientSecret": "" }
}
```

- Una cuenta con clave vacía se pide en pantalla al ejecutar.
- Las credenciales para unir al dominio **nunca** se guardan: se piden cada vez.
- `dashboard.url` vacío = no se envían reportes en vivo. Quedan en el pendrive para subirlos después.

## Registros y reportes (motor → pendrive → dashboard)

```
logs\Sala<id>\instalacion\   logs\Sala<id>\errores\   logs\Sala<id>\verificacion\   logs\SinSala\
logs\_en_curso\              (interno: registro y marca EN_CURSO mientras corre)
logs\reportes\<runId>_r<n>.json   reportes pendientes de enviar (su .log está en logs\Sala<id>\...)
logs\reportes\enviados\           reportes que el dashboard ya aceptó
logs\reportes\rechazados\         reportes que el dashboard rechazó, con <nombre>.motivo.txt
logs\resumen.csv                  una fila por ejecución (";" para Excel)
```

Una ejecución (`runId`) puede tener varias **revisiones**. Por ejemplo, la fase 2 genera la revisión 1 justo
antes de lanzar Deep Freeze (`deepfreeze: "lanzado"`). Si el instalador vuelve, agrega el resultado al log y
genera la revisión 2 con `deepfreeze: "ok"` o `"error"`. El dashboard muestra la revisión más alta.

### Envío al dashboard

```
POST {dashboard.url}/api/v1/reportes
Authorization: Bearer {dashboard.token}
CF-Access-Client-Id / CF-Access-Client-Secret: {cfAccessClientId} / {cfAccessClientSecret}   (si hay)
Content-Type: application/json; charset=utf-8

{ "reporte": { ...reporte... }, "log": "<contenido del .log en base64>" }
```

Respuestas que entiende el motor:
- `200` o `201` con `{"resultado": "..."}`: aceptado; el reporte pasa a `enviados\`.
- `409` o `422` con `{"error": "..."}` (en español), o `413`: rechazado; pasa a `rechazados\` con el motivo.
- Cualquier otra cosa queda pendiente: sin red, `401`, `403`, `5xx`, una redirección (el motor no las sigue) o un
  `200` de otra página, como el inicio de sesión de Cloudflare Access o un filtro web.

Si el registro cambió desde que se escribió el reporte (una revisión que quedó pendiente antes del resultado de Deep
Freeze), se envía sin `log`. La última revisión sí lo lleva.

Prueba de conexión (la usan `COMPROBAR.bat` y `PROBAR-CONEXION.bat`, con las mismas cabeceras):

```
GET {dashboard.url}/api/v1/ping   ->  200 {"ok": true, "servicio": "labsetup-dashboard", "version": "1.5.0"}
                                      401 token incorrecto; 403 API desactivada o Cloudflare Access lo rechazó
```

El dashboard y sus modos (red interna, Cloudflare Tunnel + Access) están en [dashboard.md](dashboard.md) y
[cloudflare.md](cloudflare.md).

Después de un envío aceptado, el motor reintenta hasta 20 reportes pendientes del pendrive.

### Reporte de una ejecución (`esquema: labsetup.reporte/1`)

```json
{
  "esquema": "labsetup.reporte/1",
  "runId": "3f2c8a8e-1d7b-4c55-9a0e-6b1f0e2d9c41",
  "revision": 1,
  "versionLabSetup": "1.0.0",
  "inicio": "2026-12-11T11:58:02-03:00",
  "fin": "2026-12-11T12:05:49-03:00",
  "equipo": "SEDWSA01LC0105",
  "equipoAnterior": "PLANTILLA-PC",
  "serie": "ABC1234XYZ",
  "sala": { "id": "101", "nombre": "Laboratorio 101", "prefijo": "SEDWSA01LC01", "cantidadEquipos": 30, "configuradaPor": "Ana Pérez" },
  "tecnico": "Ana Pérez",
  "fase": "F2",
  "tipoEquipo": "alumno",
  "resultado": "ok",
  "errores": 0,
  "avisos": 1,
  "modulos": { "autologon": "ok", "netsupport": "ok", "office": "aviso", "deepfreeze": "lanzado" },
  "programas": { "7zip": "ok" },
  "pasos": [
    { "paso": "NetSupport School (alumno, sala LAB101)", "estado": "ok", "mensajes": ["client32u.ini: LAB101"] }
  ],
  "log": { "archivo": "SEDWSA01LC0105_20261211_115802_F2.log", "bytes": 18234, "sha256": "<64 hex en minúsculas>" }
}
```

**Valores de los campos**
- `fase`: `F1`, `F2` o `F3`.
- `tipoEquipo`: `alumno` o `profesor`.
- `resultado`: `ok`, `errores` o `cortado`. `cortado` es una ejecución anterior que algo cerró desde afuera;
  lo detecta la ejecución siguiente.
- Estado de cada módulo y programa: `ok`, `aviso`, `error`, `omitido` (inactivo o no aplica a este tipo de
  equipo) o `lanzado` (Deep Freeze: el instalador quedó corriendo y reinicia solo).

- `equipo`: el nombre que tendrá el PC (en la fase 1 es el nombre nuevo, que se aplica al reiniciar).
  `equipoAnterior`: el nombre al empezar.

**Reglas del dashboard**
- Un reporte es único por `runId` + `revision`.
- Un log es único por `sha256`.
- Se acepta:
  - un reporte nuevo (o una revisión nueva de un `runId` ya recibido);
  - el mismo reporte otra vez (responde "ya existe", sin cambios);
  - un log cuyo hash coincide con un reporte ya recibido.
- Se rechaza:
  - un `runId` + `revision` ya recibido con otro contenido;
  - un log que no coincide con el `sha256` de su reporte;
  - JSON que no cumple este esquema;
  - archivos de más de 10 MB.
- Nunca se sobrescribe nada.
