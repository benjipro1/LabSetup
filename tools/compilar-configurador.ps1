# Compila LabSetup.exe (Release) y lo deja en publicar\LabSetup.exe. Necesita el SDK de .NET (dotnet).
$raiz = Split-Path $PSScriptRoot -Parent
dotnet build (Join-Path $raiz 'configurador') -c Release -nologo -v q
if ($LASTEXITCODE -ne 0) { Write-Host "La compilacion fallo" -ForegroundColor Red; exit 1 }
$pub = Join-Path $raiz 'publicar'
New-Item -ItemType Directory -Force $pub | Out-Null
Copy-Item (Join-Path $raiz 'configurador\bin\Release\net48\LabSetup.exe') $pub -Force
$exe = Get-Item (Join-Path $pub 'LabSetup.exe')
Write-Host "Listo: $($exe.FullName) ($([Math]::Round($exe.Length / 1KB)) KB). Es portable: copialo junto a su carpeta LabSetup-datos." -ForegroundColor Green
