@echo off
rem LabSetup - revisa que el pendrive este completo (no cambia el equipo, no pide administrador).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0motor\LabSetup.ps1" -Comprobar
