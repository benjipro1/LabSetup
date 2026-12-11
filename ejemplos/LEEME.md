# Ejemplos

Datos **ficticios** que muestran el formato descrito en [`docs/formato-datos.md`](../docs/formato-datos.md).

- `LabSetup/`: cómo queda un pendrive preparado (sin los instaladores, que no se versionan).
  - `config/tecnico.ejemplo.json` y `config/secretos.ejemplo.json`: en un pendrive real se llaman
    `tecnico.json` y `secretos.json`.
  - `salas/Sala101`: sala completa (Wi-Fi, dominio, NetSupport, Office, Deep Freeze y dos programas extra).
  - `salas/Sala102`: sala mínima (cable, sin dominio, cuenta local, sin módulos).
  - `programas/visor-ejemplo`: usa todos los tipos de acción y comodines.
- `reporte.ejemplo.json`: lo que el motor envía al dashboard al terminar una fase.
