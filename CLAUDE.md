# LabSetup

Herramienta para configurar los PCs de salas de computación después de clonarlos. Se habla español en el
código, los mensajes y la documentación. **Repositorio público**: nunca escribir datos reales de una
institución (dominio, redes, cuentas, nombres de equipos, IPs, licencias, claves). Esos datos viven solo en
los JSON del pendrive y del área de trabajo. Los ejemplos usan datos ficticios: `ejemplo.local`, `EJEMPLO`,
`LAB_WIFI`, el prefijo `SEDWSA01LC` y las IPs de documentación `192.0.2.x`.

Si existe `CLAUDE.local.md` (privado y no versionado), ahí están los datos y el historial del lugar de
trabajo real.

## Componentes
- `motor/`: corre en el PC de la sala desde el pendrive (`INICIAR.bat` → PowerShell **5.1**).
  - Archivos `.ps1` en **ASCII** (sin tildes ni ñ), porque PowerShell 5.1 lee mal UTF-8 sin BOM.
  - Validar la sintaxis con `[System.Management.Automation.Language.Parser]::ParseFile(...)`.
  - Fases: F1 red, nombre y dominio (reinicia) → F2 Autologon, módulos y programas (termina en Deep Freeze o
    en un reinicio) → F3 verificación.
- `dashboard/`: Rust (Axum + SQLite + Askama + htmx, con estilos y letra propios embebidos), en un contenedor Docker detrás
  de un túnel de Cloudflare con Access (o en la red interna con usuario y contraseña).
  - En este PC no hay Rust: compilar y probar con Docker (ver "Dashboard" abajo).
- El formato de todos los JSON está en `docs/formato-datos.md`. Es el contrato entre el motor y el
  dashboard: si cambia, se actualizan los dos y los ejemplos.

## Reglas
- **Git Flow:** nunca se hace commit directo en `main`.
  - `feature/<tema>` sale de `develop` y vuelve a `develop` con `merge --no-ff`.
  - `release/X.Y.Z` sale de `develop`. Ahí se sube la versión y el CHANGELOG. Se cierra con merge a `main` (con
    la etiqueta `vX.Y.Z`) y a `develop`.
  - `hotfix/X.Y.Z` sale de `main` y se cierra igual que un release.
  - **La versión acompaña el avance** (lo pidió el usuario): al terminar un grupo de funciones, proponer el release sin
    esperar a que lo pida. Sube el segundo número si hay funciones nuevas (1.3.0 → 1.4.0) y el tercero si solo son
    correcciones (1.3.0 → 1.3.1). Mientras tanto, cada cambio se anota en `[Sin publicar]` del CHANGELOG. El número va
    en `motor/LabSetup.ps1`, `dashboard/Cargo.toml` y `dashboard/Cargo.lock`.
  - Antes de hacer push, etiquetar o hacer merge a `main`, pregúntale al usuario.
- Antes de cada commit corre `tools/verificar-publico.ps1` (hook en `.githooks`; se activa con
  `tools/instalar-hooks.ps1`). No saltarlo con `--no-verify`.
- `.gitattributes` tiene `* -text`: Git no cambia los finales de línea, porque los archivos del motor se
  comparan por hash con el pendrive.
- Lecciones del motor que no hay que perder al refactorizar (vienen de uso real):
  - Unir al dominio con `Rename-Computer` + `Add-Computer -Options JoinWithNewName,AccountCreate` contra un
    DC con IP interna verificada (389 y 445), con un máximo de 2 intentos.
  - Corregir la hora contra el DC si difiere en más de 60 s.
  - No iniciar desde el script servicios de control remoto recién instalados: el EDR corporativo corta el
    proceso. Se dejan en automático para que arranquen con el reinicio.
  - `Setup.exe` de algunos instaladores vuelve antes que su MSI: esperar mientras el mutex
    `Global\_MSIExecute` siga tomado.
  - `trap` global + marca `EN_CURSO_<serie BIOS>` para detectar cortes desde afuera.
  - `netsh wlan delete profile` devuelve 0 aunque no encuentre el perfil.
  - En PS 5.1, `@(... | ConvertFrom-Json)` envuelve el arreglo: asignar a una variable primero.
  - En PS 5.1 (build 26100), `@($lista)` con una `List[object]` falla con "Los tipos de argumentos no
    coinciden": usar `[object[]]$lista` o `.ToArray()`.
  - En PS 5.1, `Get-Content` sin `-Encoding UTF8` lee los archivos UTF-8 como ANSI y rompe las tildes. Para
    leer o escribir docs y JSON, usar `[IO.File]::ReadAllText/WriteAllText` con UTF-8 sin BOM.

## Todo desde el dashboard
- La 2.0.0 quitó `LabSetup.exe` y el dashboard hace lo suyo: claves y archivos cifrados, salas y programas, y preparar el
  pendrive. El formato del pendrive (`docs/formato-datos.md`) no cambia.
- El código anterior sirve de referencia: `git show v1.5.0:configurador/src/<archivo>` (`Ui/AsistenteSala.cs`, `Validador.cs`,
  `Detector.cs`, `KitBase.cs`, `Pendrive.cs`, `NetSupportIni.cs`).
- **Interfaz para operadores, no informáticos:** preguntas simples, mensajes que dicen qué hacer y sin direcciones ni datos
  técnicos a la vista. Lo de cada sala se pregunta al crearla: cada operador tiene salas distintas.
- El nombre de cada persona vive en el dashboard (tabla `nombres`, **Usuarios**): Access solo entrega el correo.
- **Versión:** `$script:Version` del motor = `version` de `dashboard/Cargo.toml` (CI lo exige) = etiqueta `vX.Y.Z`. Anotar los
  cambios en `CHANGELOG.md`.
- **CI** (`.github/workflows/ci.yml`): verificar-publico, sintaxis y ASCII del motor, versión, `probar-motor`, `simular-sala`, la
  imagen del dashboard con `probar-dashboard` y, en Windows, el pendrive que esta preparó (`probar-pendrive`).

## Dashboard (`dashboard/`)
- Imagen: `docker build -f dashboard/Dockerfile -t labsetup-dashboard:prueba .` desde la raíz. Usa
  `ejemplos/` en las pruebas, y `Dockerfile.dockerignore` deja fuera todo lo demás (nunca `publicar/`).
  - Corre `cargo test` al construir.
  - Para iterar más rápido: `cargo test` en un contenedor `rust:1-slim-trixie`, con volúmenes para el registro
    de cargo y para `target`.
- Prueba de punta a punta: `tools/probar-dashboard.ps1`. Levanta contenedores en el puerto 18080 y prueba la API,
  los duplicados, la subida, la exportación y los modos de acceso. La CI la corre antes de publicar en ghcr.io.
- `Cargo.toml` también lleva la versión: la CI exige que coincida con el motor.
- Modos por variables de entorno (`docs/dashboard.md`): `LABSETUP_TOKEN` (API), `LABSETUP_USUARIO`/`CLAVE`
  (páginas), `LABSETUP_ACCESO` = `no` | `confiar` | `validar` (+ `LABSETUP_CF_EQUIPO`, `LABSETUP_CF_AUD`).
- El reporte se guarda en JSON canónico (claves ordenadas): el mismo contenido con otro orden es "ya existe";
  con otro contenido, `409`.
- Pantallas: `static/app.css` es todo el estilo (sin framework; colores y clases de estado explicados arriba del
  archivo). `static/sala.js` ubica los equipos en el mapa y edita la distribución; Rust solo la valida y la guarda
  (`src/distribucion.rs`, tabla `distribuciones`).
  - Lo que se actualiza solo está en `avance_datos.html` y `sala_datos.html` (htmx, cada 30 s). htmx repone las
    clases del servidor al terminar el cambio: por eso `sala.js` aplica su estado también en `afterSettle`.
  - Las tarjetas del inicio van siempre con el porcentaje, la barra y las cinco cifras: es lo que más usan.
  - `src/ayuda.rs` repite las causas de `Explicar-Error` (`motor/LabSetup.ps1`): si cambia una, cambiar la otra.
- Roles (`src/usuarios.rs`, `src/admin.rs`): Operador y Administrador. La identidad es el correo de Access; los de
  `LABSETUP_ADMINS` son fijos. Toda ruta nueva del panel va dentro de `panel` en `rutas()` (main.rs): ahí
  `solo_admin` exige el rol y, para los cambios, la cabecera de htmx (contra CSRF). Los cambios se anotan con
  `historial::anotar` en la misma transacción.
- Kit base (`src/admin_kit.rs`): `claves.rs` (claves), `almacen.rs` (archivos por bloques cifrados), `subidas.rs` (envíos de
  16 MB desde `static/subidas.js`), `kit.rs` (qué falta) y `nomenclatura.rs`. Todo se cifra con `LABSETUP_LLAVE`
  (`cifrado.rs`), y cada valor o bloque va atado a su lugar: **mover o renombrar algo obliga a cifrarlo de nuevo.**
  - Una clave nunca va en una página, un mensaje, el Historial ni un `println!`, tampoco al devolver un formulario con error.
  - El disco se lee y escribe sin tomar la base (`almacen::recibir`). `ruta_valida` decide qué se puede guardar.
- Configurar (`src/configurar.rs`, operadores): `config_salas.rs` (sala.json, `Escrito` = lo del asistente, `validar` por paso y
  `faltas`), `programas.rs` (programa.json) y `detector.rs`. Todo se revisa y calcula en Rust; `static/configurar.js` solo
  muestra. Exige una persona con cuenta (`Identidad::es_persona`): el token de servicio va en los pendrives.
- Deep Freeze Cloud: `deepfreeze.rs` (datos de la consola y el mensaje para pedir el instalador). No todos los operadores tienen
  acceso a esa consola: la interfaz dice que se le pide a un administrador de ella. El grupo no se puede leer del `.exe`.
- Preparar pendrives: `pendrive.rs` (qué lleva y el `.zip`; el motor va dentro del binario con `include_dir`), `preparar.rs`
  (rutas) y `static/pendrive.js` (escritura directa). Lo preparado vive en memoria, con las claves descifradas, y solo lo baja
  quien lo pidió. `importar.rs` + `static/importar.js` traen una carpeta; los datos pasan por las mismas validaciones.
  - Para probar `pendrive.js` sin un pendrive: `Pendrive.escribir` acepta una carpeta de `navigator.storage.getDirectory()`. Ojo: ahí el
    navegador no aplica su lista de tipos prohibidos (`.ini`, `.cfg`, `.dll`, `.manifest`, `.scf`, `.lnk`, `.url`), que en un
    pendrive real rechaza con TypeError y ni siquiera lista. Esos van en `config/aparte.zip` (`Completar-Pendrive` en el motor).
- Alertas (`src/equipos.rs`): comparan la serie y el nombre del reporte más reciente de cada uno. `Get-Serie` del
  motor pone el nombre del equipo si la BIOS no trae serie: esas y las de relleno se ignoran. Las salas y lo
  exportado usan `db.visibles()` (sin los ocultos y solo la ronda actual); `db.sin_ocultos()` suma las rondas
  anteriores y `db.ejecuciones()` trae todo.
- Rondas (`src/salas.rs`): una ejecución es de la ronda si su primera revisión llegó después de iniciarla y no corrió
  más de 12 h antes (margen por los relojes de los PCs). `salas::conocidas` son las que se muestran sin reportes.
- El respaldo (`src/respaldo.rs`) se arma mientras se descarga; `probar-dashboard.ps1` lo restaura en otro contenedor.
- Borrar un registro (`src/archivos.rs`) quita el `.log` y deja la marca; los reportes nunca se borran.
- Quién hizo cada equipo: `tecnico` del reporte es quien lo elige en el PC (`Elegir-Operador`), `pendriveDe` el dueño del pendrive.
  `src/personas.rs` lo junta por nombre (Administración → Trabajo, la sala y la hoja *Por persona*).
- Las vistas se arman en Rust (`src/vista.rs`) a partir de la última revisión de cada `runId`. El estado de
  un PC es su ejecución más reciente (por `fin`).

## Pruebas del motor
- `COMPROBAR.bat` (o `LabSetup.ps1 -Comprobar`) valida un pendrive sin tocar nada y sin pedir admin.
- Prueba en seco: `tools/probar-motor.ps1`. Arma un pendrive con `ejemplos/` + `motor/` y prueba la configuración,
  los comodines, las acciones, los reportes, el envío a un dashboard falso en localhost y la detección de cortes.
  Sale con 1 si algo falla.
- Simulación de una sala: `tools/simular-sala.ps1`. Corre el `LabSetup.ps1` real con 13 PCs ficticios; las órdenes que
  tocan el equipo están imitadas en `tools/simulador/imitaciones.ps1`. **Si el motor empieza a usar otro comando que
  cambie el equipo, agregarle su imitación antes de correrla.**
  - Con `-Dashboard <url> -Token <token>` envía a un dashboard de prueba. Nunca al real: los reportes no se borran.
- Pendrive de punta a punta: `tools/probar-dashboard.ps1 -GuardarZip x.zip` y después `tools/probar-pendrive.ps1 -Zip x.zip`.
- Un reporte es "enviado" solo si la respuesta trae `"resultado"` (`Enviar-Reporte`): Cloudflare Access y los filtros
  web también responden 200.
- El dominio, los instaladores, Deep Freeze y el antivirus reales solo se prueban en un PC de sala.
