<#
    simular-sala.ps1 - Pasa PCs ficticios por las 3 fases con el LabSetup.ps1 real (la usa la CI). Tarda unos 30 s.

    Uso: tools\simular-sala.ps1 [-Dest <carpeta temporal>] [-Puerto 18091]
         tools\simular-sala.ps1 -Dashboard http://127.0.0.1:8080 -Token <token>    contra un dashboard de PRUEBA, sin
         inicio de sesion. Nunca contra el real: los reportes no se borran.
         tools\simular-sala.ps1 -Modelo <carpeta LabSetup>    con un pendrive preparado con las salas de ejemplo (lo usa
         tools\probar-pendrive.ps1).

    No toca el equipo: tools\simulador\imitaciones.ps1 sustituye el cambio de nombre, el dominio, los instaladores, los
    servicios y el reinicio. Cuatro pendrives trabajan a la vez, con equipos que terminan bien y otros que fallan.
    Sale con 1 si algo falla. Lo que no cubre: dominio, instaladores, Deep Freeze y antivirus reales.
#>
param([string]$Dest = (Join-Path $env:TEMP 'labsetup-simulacion'), [int]$Puerto = 18091, [string]$Dashboard = '',
      [string]$Token = 'token-de-prueba', [string]$Modelo = '', [string]$Repo = (Split-Path $PSScriptRoot -Parent))
$ErrorActionPreference = 'Stop'
$script:Fallos = 0
function Revisar($nombre, $cond) { if ($cond) { Write-Host "  PASA  $nombre" -ForegroundColor Green } else { Write-Host "  FALLA $nombre" -ForegroundColor Red; $script:Fallos++ } }

# ---------- pendrive modelo: ejemplos\ + motor\ ----------
if ((Test-Path $Dest) -and -not (Test-Path "$Dest\simulacion.txt")) { throw "$Dest ya existe y no es de una simulacion: elige otra carpeta" }
Remove-Item $Dest -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Dest, "$Dest\recibidos", "$Dest\pcs" | Out-Null
$Dest = (Resolve-Path $Dest).ProviderPath
'Carpeta de tools\simular-sala.ps1 (se borra en cada simulacion)' | Set-Content "$Dest\simulacion.txt"
$m = "$Dest\modelo"
if ($Modelo) { Copy-Item $Modelo $m -Recurse } else {
Copy-Item "$Repo\ejemplos\LabSetup" $m -Recurse
Rename-Item "$m\config\tecnico.ejemplo.json" 'tecnico.json'
New-Item -ItemType Directory "$m\motor" | Out-Null
Copy-Item "$Repo\motor\LabSetup.ps1" "$m\motor"; Copy-Item "$Repo\motor\modulos" "$m\motor\modulos" -Recurse
foreach ($f in 'programas\7zip\7z2408-x64.exe', 'programas\autologon\Autologon64.exe', 'programas\netsupport\Setup.exe', 'salas\Sala101\archivos\deepfreeze\DFCloud_Sala101.exe') {
    New-Item -ItemType File -Force "$m\$f" | Out-Null
}
New-Item -ItemType Directory -Force "$m\salas\Sala101\archivos\netsupport" | Out-Null
foreach ($f in 'client32u.ini', 'client32.ini') { [IO.File]::WriteAllText("$m\salas\Sala101\archivos\netsupport\$f", "0x00000000`r`nRoomSpec=LAB101`r`n") }
$sec = [IO.File]::ReadAllText("$m\config\secretos.ejemplo.json") | ConvertFrom-Json
# Claves de relleno, armadas aqui para que verificar-publico no las confunda con claves reales
$sec.office.'office-2024'[0].clave = @('A' * 5) * 5 -join '-'; $sec.office.'office-2024'[1].clave = @('B' * 5) * 5 -join '-'
$sec.cuentas.'EJEMPLO\lab-docente' = 'clave-de-lab-docente'
[IO.File]::WriteAllText("$m\config\secretos.json", ($sec | ConvertTo-Json -Depth 8))
# El visor de ejemplo escribe en el registro y en servicios: queda fuera
$sala = [IO.File]::ReadAllText("$m\salas\Sala101\sala.json") | ConvertFrom-Json
$sala.programas = @($sala.programas | Where-Object id -eq '7zip')
[IO.File]::WriteAllText("$m\salas\Sala101\sala.json", ($sala | ConvertTo-Json -Depth 8))
}
# Unico cambio al motor: en vez de pedir administrador, carga las imitaciones
$t = [IO.File]::ReadAllText("$m\motor\LabSetup.ps1")
$n = [regex]::Replace($t, '(?m)^\$esAdmin = .*$', '$esAdmin = $true; . $env:SIM_MOCK')
if ($n -eq $t) { throw 'No se encontro la linea $esAdmin en LabSetup.ps1: la simulacion no puede cargar las imitaciones' }
[IO.File]::WriteAllText("$m\motor\LabSetup.ps1", $n)

# ---------- ejecutar ----------
$falso = "http://localhost:$Puerto"
$ok = if ($Dashboard) { $Dashboard.TrimEnd('/') } else { "$falso/ok" }
$sinRed = 'http://localhost:9'
$planes = [ordered]@{
    A = "01,1,ok,$ok;01,2,ok,$ok;01,3,ok,$ok;00,1,ok,$ok;00,2,ok,$ok;00,3,ok,$ok"
    B = "02,1,clave-mala,$ok;03,2,office,$ok;04,2,df-reintento,$ok;07,2,inesperado,$ok;10,2,df-falla,$ok"
    C = "05,2,ok,$sinRed;05,3,ok,$ok;06,2,corte,$ok;06,2,ok,$ok;11,0,sin-dominio,$ok;11,0,ok,$ok"
    D = "08,2,ok,$falso/access;08,3,ok,$ok;09,2,ok,$falso/portal;b03,1,ok,$ok;b03,2,ok,$sinRed"
}
Write-Host "Simulando 13 PCs en 4 pendrives..."
$servidor = Start-Job -ArgumentList "$PSScriptRoot\simulador\dashboard-falso.ps1", $Dest, $Puerto -ScriptBlock { param($f, $b, $p) & $f -Base $b -Puerto $p }
try {
    for ($i = 0; $i -lt 50; $i++) { try { Invoke-WebRequest "$falso/portal" -UseBasicParsing -TimeoutSec 2 | Out-Null; break } catch { Start-Sleep -Milliseconds 200 } }
    if ($i -eq 50) { Receive-Job $servidor; throw "El dashboard falso no respondio en el puerto $Puerto" }
    $jobs = foreach ($k in $planes.Keys) { Start-Job -ArgumentList "$PSScriptRoot\simulador\pendrive.ps1", $Dest, $k, $planes[$k], $Token -ScriptBlock { param($f, $b, $l, $p, $t) & $f -Base $b -Letra $l -Plan $p -Token $t } }
    $null = $jobs | Wait-Job -Timeout 240
    $corridas = @($jobs | Receive-Job)
    Revisar "los 4 pendrives terminaron" (-not ($jobs | Where-Object State -ne 'Completed'))
    $jobs | Remove-Job -Force
} finally { 'x' | Set-Content "$Dest\parar.txt"; $servidor | Wait-Job -Timeout 5 | Out-Null; $servidor | Remove-Job -Force }

# ---------- revisar ----------
function Reportes([string]$letra, [string]$equipo, [string]$sub = 'enviados') {
    # Reportes de un equipo en una carpeta del pendrive ('' = pendientes), por fecha de termino y revision
    # La coma conserva la lista cuando hay un solo reporte (si no, PowerShell 5.1 la pierde y .Count queda vacio)
    , @(Get-ChildItem "$Dest\pend$letra\LabSetup\logs\reportes\$sub" -Filter *.json -File -ErrorAction SilentlyContinue |
        ForEach-Object { [IO.File]::ReadAllText($_.FullName) | ConvertFrom-Json } | Where-Object equipo -like "*$equipo" | Sort-Object fin, revision)
}
function Salida([string]$equipo, [string]$archivo) { [IO.File]::ReadAllText("$Dest\pcs\$equipo\$archivo.txt") }
function Codigo([string]$equipo, [string]$esc) { ($corridas | Where-Object { $_.Equipo -like "*$equipo" -and $_.Escenario -eq $esc } | Select-Object -First 1).Codigo }

Write-Host "`n== Equipos que terminan bien =="
Revisar "ninguna orden real quedo sin imitar" (-not ($corridas | Where-Object Codigo -eq 9) -and $corridas.Count -eq 22)
$r = Reportes A 0101
Revisar "alumno: F1, F2 (2 revisiones) y F3 enviadas y sin errores" ($r.Count -eq 4 -and -not ($r | Where-Object resultado -ne 'ok'))
Revisar "alumno: se renombro, se unio al dominio y reinicio" ((Get-Content "$Dest\pcs\SEDWSA01LC0101\acciones.txt" -Raw) -match '(?s)renombrar SEDWSA01LC0101.*unir ejemplo\.local.*reinicio')
$r = Reportes A 0100
Revisar "profesor: sin Deep Freeze y verificado" (($r | Where-Object fase -eq 'F2').modulos.deepfreeze -eq 'omitido' -and $r[-1].fase -eq 'F3' -and $r[-1].resultado -eq 'ok')

Write-Host "`n== Quien configuro cada equipo =="
$r = Reportes A 0101; $dueno = ([IO.File]::ReadAllText("$m\config\tecnico.json") | ConvertFrom-Json).nombre
$f3 = @($r | Where-Object fase -eq 'F3')[0].tecnico
Revisar "la fase 1 y la 2, el dueno del pendrive; la 3, otra persona" (-not ($r | Where-Object { $_.fase -ne 'F3' -and $_.tecnico -ne $dueno }) -and $f3 -and $f3 -ne $dueno -and -not ($r | Where-Object pendriveDe -ne $dueno))
Revisar "el equipo siguiente vuelve a preguntar, sin suponer a nadie" ((Reportes A 0100)[0].tecnico -eq $dueno)

Write-Host "`n== Equipos con problemas =="
$r = Reportes B 0102; Revisar "clave de dominio mala: error en F1" ($r.Count -eq 1 -and $r[0].resultado -eq 'errores' -and (Codigo 0102 'clave-mala') -eq 1)
$r = Reportes B 0103; Revisar "clave de Office rechazada: error solo en Office" ($r[-1].modulos.office -eq 'error' -and $r[-1].modulos.netsupport -eq 'ok')
$r = Reportes B 0104
Revisar "Deep Freeze al segundo intento: termina bien, con aviso" ($r[-1].resultado -eq 'ok' -and $r[-1].errores -eq 0 -and $r[-1].avisos -eq 1 -and $r[-1].modulos.deepfreeze -eq 'ok' -and $r[-1].pasos[-1].estado -eq 'aviso')
Revisar "Deep Freeze al segundo intento: registro en instalacion\" ((Get-ChildItem "$Dest\pendB\LabSetup\logs\Sala101\instalacion" -Filter '*0104*').Count -eq 1 -and -not (Get-ChildItem "$Dest\pendB\LabSetup\logs\Sala101\errores" -Filter '*0104*'))
$r = Reportes B 0110
Revisar "Deep Freeze falla 3 veces: un error, con su paso" ($r[-1].resultado -eq 'errores' -and $r[-1].errores -eq 1 -and $r[-1].modulos.deepfreeze -eq 'error' -and $r[-1].pasos[-1].estado -eq 'error')
Revisar "error inesperado de credenciales: no culpa a la red" ((Salida SEDWSA01LC0107 F2_inesperado) -match 'Que hacer: Usuario o contrasena')
$r = Reportes C 0106; Revisar "corte: se reporta y la fase se puede repetir" (($r | Where-Object resultado -eq 'cortado') -and $r[-1].resultado -eq 'ok')
Revisar "menu: con nombre y sin dominio sugiere la fase 1" ((Salida SEDWSA01LC0111 F0_sin-dominio) -match 'Enter = 1')
Revisar "menu: con nombre y dominio sugiere la fase 2" ((Salida SEDWSA01LC0111 F0_ok) -match 'Enter = 2')

Write-Host "`n== Reportes que no llegan =="
Revisar "sin red: lo pendiente se envia despues y nada se rechaza" ((Reportes C 0105).Count -eq 3 -and (Reportes C 0105 '').Count -eq 0 -and (Reportes C 0105 'rechazados').Count -eq 0)
Revisar "Cloudflare Access pide sesion: no se da por enviado" ((Salida SEDWSA01LC0108 F2_ok) -match 'No se pudo enviar' -and (Salida SEDWSA01LC0108 F2_ok) -notmatch 'Reporte enviado')
Revisar "Cloudflare Access: se envia al recuperar la conexion" ((Reportes D 0108).Count -eq 3 -and (Reportes D 0108 '').Count -eq 0)
Revisar "filtro web que responde 200: no se da por enviado" ((Salida SEDWSA01LC0109 F2_ok) -notmatch 'Reporte enviado')
Revisar "filtro web: se envia con el siguiente equipo" ((Reportes D 0109).Count -eq 2)
Revisar "sin red: el reporte queda pendiente en el pendrive" ((Reportes D 0203 '').Count -eq 1)
$enviados = foreach ($k in $planes.Keys) { Get-ChildItem "$Dest\pend$k\LabSetup\logs\reportes\enviados" -Filter *.json -File }
if ($Dashboard) {
    $web = Invoke-WebRequest "$ok/exportar/ejecuciones.csv" -UseBasicParsing
    $csv = [Text.Encoding]::UTF8.GetString($web.RawContentStream.ToArray())
    $faltan = @($enviados | Where-Object { $csv -notmatch ($_.BaseName -replace '_r\d+$', '') })
} else {
    $faltan = @($enviados | Where-Object { -not (Test-Path "$Dest\recibidos\$($_.Name)") })
    $r5 = @(Get-ChildItem "$Dest\recibidos" | ForEach-Object { [IO.File]::ReadAllText($_.FullName) | ConvertFrom-Json } | Where-Object { $_.equipo -like '*0105' -and $_.fase -eq 'F2' } | Sort-Object revision)
    Revisar "sin red: la revision vieja va sin registro y la ultima con el" ($r5.Count -eq 2 -and -not $r5[0].conLog -and $r5[1].conLog)
}
Revisar "todo lo que dice 'enviado' esta en el dashboard ($(@($enviados).Count) reportes)" (@($enviados).Count -gt 0 -and -not $faltan)

Write-Host "`nRESULTADO: $(if ($script:Fallos) { "$script:Fallos prueba(s) FALLARON (detalle en $Dest\pcs)" } else { 'todas las pruebas pasaron' })" -ForegroundColor $(if ($script:Fallos) { 'Red' } else { 'Green' })
exit $(if ($script:Fallos) { 1 } else { 0 })
