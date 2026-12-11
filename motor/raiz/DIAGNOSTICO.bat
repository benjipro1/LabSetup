@echo off
rem LabSetup - junta informacion para investigar un problema (solo lee). Resultado en logs\Sala<id>\diagnostico\.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0motor\Diagnostico.ps1"
