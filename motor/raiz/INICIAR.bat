@echo off
rem LabSetup - configurar este PC (fases 1, 2 y 3). Pide permisos de administrador.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0motor\LabSetup.ps1"
if errorlevel 1 (
    echo.
    echo El motor termino con error. Revisa el mensaje de arriba y la carpeta logs\.
    pause
)
