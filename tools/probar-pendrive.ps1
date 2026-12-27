<#
    probar-pendrive.ps1 - Revisa en Windows un pendrive (.zip) preparado por el dashboard con las salas de ejemplo.

    Uso: tools\probar-dashboard.ps1 -GuardarZip <ruta>.zip        lo prepara (tambien en Linux, en la CI)
         tools\probar-pendrive.ps1 -Zip <ruta>.zip [-Dest <carpeta temporal>]

    Comprueba que el .zip se descomprime, que el motor es el de este repositorio, que COMPROBAR.bat lo da por bueno y que
    con el se puede configurar la sala simulada (tools\simular-sala.ps1). Sale con 1 si algo falla.
#>
param([string]$Zip, [string]$Dest = (Join-Path $env:TEMP 'labsetup-pendrive'), [string]$Repo = (Split-Path $PSScriptRoot -Parent))
$ErrorActionPreference = 'Stop'
$script:Fallos = 0
if (-not $Zip) { throw "Falta -Zip <ruta del .zip>" }
function Revisar($nombre, $cond) { if ($cond) { Write-Host "  PASA  $nombre" -ForegroundColor Green } else { Write-Host "  FALLA $nombre" -ForegroundColor Red; $script:Fallos++ } }

if ((Test-Path $Dest) -and -not (Test-Path "$Dest\pendrive.txt")) { throw "$Dest ya existe y no es de esta prueba: elige otra carpeta" }
Remove-Item $Dest -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Dest | Out-Null
'Carpeta de tools\probar-pendrive.ps1 (se borra en cada prueba)' | Set-Content "$Dest\pendrive.txt"
$Dest = (Resolve-Path $Dest).ProviderPath; $Zip = (Resolve-Path $Zip).ProviderPath

Write-Host "`n== El .zip =="
Expand-Archive $Zip "$Dest\a"
$L = "$Dest\a\LabSetup"
Revisar "Windows lo descomprime: queda la carpeta LabSetup" ((Test-Path "$L\INICIAR.bat") -and @(Get-ChildItem "$Dest\a").Count -eq 1)
# tar.exe usa libarchive, como el Mac
New-Item -ItemType Directory "$Dest\b" | Out-Null
& "$env:WINDIR\System32\tar.exe" -xf $Zip -C "$Dest\b"
$lista = { param($d) @(Get-ChildItem $d -Recurse -File | ForEach-Object { "$($_.FullName.Substring($d.Length)) $((Get-FileHash $_.FullName).Hash)" }) -join "`n" }
Revisar "otro programa (libarchive) saca lo mismo" ($LASTEXITCODE -eq 0 -and (& $lista "$Dest\a") -eq (& $lista "$Dest\b"))
$distintos = foreach ($f in Get-ChildItem "$Repo\motor" -Recurse -File) {
    $rel = $f.FullName.Substring("$Repo\motor\".Length)
    $en = if ($rel -like 'raiz\*') { "$L\$($rel.Substring(5))" } else { "$L\motor\$rel" }
    if (-not (Test-Path $en) -or (Get-FileHash $en).Hash -ne (Get-FileHash $f.FullName).Hash) { $rel }
}
Revisar "el motor es el de este repositorio" (-not $distintos)

Write-Host "`n== COMPROBAR.bat =="
# Sin direccion: el dashboard que lo preparo ya no esta
$sec = [IO.File]::ReadAllText("$Dest\b\LabSetup\config\secretos.json") | ConvertFrom-Json; $sec.dashboard.url = ''
[IO.File]::WriteAllText("$Dest\b\LabSetup\config\secretos.json", ($sec | ConvertTo-Json -Depth 8))
# Al final pide Enter para cerrar
$salida = '' | powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$Dest\b\LabSetup\motor\LabSetup.ps1" -Comprobar | Out-String
Revisar "lo da por bueno, con las dos salas" ($salida -match 'RESULTADO: pendrive listo' -and $salida -match 'Laboratorio 101' -and $salida -match 'Sala de prueba sin dominio')
if ($script:Fallos) { Write-Host $salida }

Write-Host "`n== Configurar la sala simulada con el =="
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\simular-sala.ps1" -Dest "$Dest\simulacion" -Modelo $L
Revisar "la sala simulada termina bien" ($LASTEXITCODE -eq 0)

Write-Host "`nRESULTADO: $(if ($script:Fallos) { "$script:Fallos prueba(s) FALLARON" } else { 'todas las pruebas pasaron' })" -ForegroundColor $(if ($script:Fallos) { 'Red' } else { 'Green' })
exit $(if ($script:Fallos) { 1 } else { 0 })
