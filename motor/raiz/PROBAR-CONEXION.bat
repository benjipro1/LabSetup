@echo off
rem LabSetup - prueba si este PC llega al dashboard (red interna o Cloudflare). No cambia nada, no pide administrador.
rem Uso: PROBAR-CONEXION.bat [direccion]   (sin direccion usa la del pendrive y deja escribir otras)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0motor\LabSetup.ps1" -ProbarConexion -Url "%~1"
