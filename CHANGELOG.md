# Cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones siguen
[SemVer](https://semver.org/lang/es/). El configurador y el motor comparten número de versión.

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
