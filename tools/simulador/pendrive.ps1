# Un pendrive de tools\simular-sala.ps1: ejecuta en orden las fases de varios PCs simulados con el LabSetup.ps1 real.
# Plan: "numero,fase,escenario,direccion;..." (numero con "b" delante = sala 102)
param([string]$Base, [string]$Letra, [string]$Plan, [string]$Token)
$ErrorActionPreference = 'Stop'
$L = "$Base\pend$Letra\LabSetup"
Copy-Item "$Base\modelo" $L -Recurse
$env:SIM_MOCK = "$PSScriptRoot\imitaciones.ps1"
foreach ($paso in $Plan -split ';') {
    $num, $fase, $esc, $url = $paso -split ','
    $sec = [IO.File]::ReadAllText("$L\config\secretos.json") | ConvertFrom-Json
    $sec.dashboard.url = $url; $sec.dashboard.token = $Token
    [IO.File]::WriteAllText("$L\config\secretos.json", ($sec | ConvertTo-Json -Depth 8))
    $b = $num -like 'b*'; $num = $num.TrimStart('b')
    $nombre = $(if ($b) { 'SEDWSB00LC02' } else { 'SEDWSA01LC01' }) + $num
    $env:SIM_PC = "$Base\pcs\$nombre"; New-Item -ItemType Directory -Force $env:SIM_PC | Out-Null
    $env:SIM_FASE = $fase; $env:SIM_ESC = $esc; $env:SIM_NUM = $num; $env:SIM_SALA = $(if ($b) { '102' } else { '101' })
    $env:SIM_SERIE = "SERIE$($env:SIM_SALA)$num"
    $env:COMPUTERNAME = $(if ($fase -eq '1') { 'CLON-PC' } else { $nombre })
    $env:SIM_SESION = $(if ($b) { "$nombre\alumno" } elseif ($num -eq '00') { 'EJEMPLO\lab-docente' } else { 'EJEMPLO\lab-alumno' })
    if ($fase -ne '1' -and -not $b -and $esc -ne 'sin-dominio') { '1' | Set-Content "$env:SIM_PC\dominio.txt" }
    $salida = "$env:SIM_PC\F${fase}_$esc.txt"
    $ErrorActionPreference = 'Continue'
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$L\motor\LabSetup.ps1" *> $salida
    $ErrorActionPreference = 'Stop'
    [pscustomobject]@{ Equipo = $nombre; Fase = $fase; Escenario = $esc; Codigo = $LASTEXITCODE }
}
