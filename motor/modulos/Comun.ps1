# Comun.ps1 - utilidades compartidas del motor (pantalla, pasos, confirmaciones, comodines, JSON).
# Se carga con "." desde LabSetup.ps1: las variables $script: son las de LabSetup.ps1.

$script:Errores         = 0
$script:Avisos          = 0
$script:Pasos           = New-Object System.Collections.Generic.List[object]   # para el reporte
$script:EstadoModulos   = [ordered]@{}
$script:EstadoProgramas = [ordered]@{}
$script:Temporales      = New-Object System.Collections.Generic.List[string]   # lo que el motor crea en el equipo
$script:PasoActual      = 'Inicio'

# ------------------------------------------------------------------ pantalla y pasos
function Paso([string]$t) {
    Write-Host "`n=== $t ===" -ForegroundColor Cyan
    $script:PasoActual = $t
    $script:Pasos.Add([ordered]@{ paso = $t; estado = 'ok'; mensajes = (New-Object System.Collections.Generic.List[string]) })
    Guardar-Marca
}
function Anotar-Paso([string]$estado, [string]$t) {
    if (-not $script:Pasos.Count) { return }
    $p = $script:Pasos[$script:Pasos.Count - 1]
    if ($p.mensajes.Count -lt 30) { $p.mensajes.Add($t) }
    $orden = @{ ok = 0; aviso = 1; error = 2 }
    if ($orden[$estado] -gt $orden[$p.estado]) { $p.estado = $estado }
}
function OK([string]$t)    { Write-Host "  [OK] $t" -ForegroundColor Green;  Anotar-Paso 'ok' $t }
function Aviso([string]$t) { Write-Host "  [!] $t" -ForegroundColor Yellow;  $script:Avisos++;  Anotar-Paso 'aviso' $t }
function Falla([string]$t) { Write-Host "  [ERROR] $t" -ForegroundColor Red; $script:Errores++; Anotar-Paso 'error' $t }
function Info([string]$t)  { Write-Host "  $t" -ForegroundColor DarkGray }

function Write-Secreto([string]$t) {
    # Se ve en pantalla pero NO queda en el registro (Start-Transcript no captura [Console]::WriteLine)
    $c = [Console]::ForegroundColor; [Console]::ForegroundColor = 'White'
    [Console]::WriteLine($t); [Console]::ForegroundColor = $c
}

function Confirmar([string]$pregunta) {
    do { $r = (Read-Host "$pregunta (S/N)").Trim().ToUpper() } until ($r -in 'S', 'N')
    return $r -eq 'S'
}

function Limpiar {
    foreach ($t in $script:Temporales) {
        if (Test-Path $t) { Remove-Item $t -Recurse -Force -ErrorAction SilentlyContinue }
    }
    $script:Temporales.Clear()
}

function Salir([int]$codigo = 0) {
    Quitar-Marca
    Limpiar
    Archivar-Log ($codigo -ne 0 -or $script:Errores -gt 0)
    if ($script:LogFinal) { Write-Host "`nRegistro: $script:LogFinal" -ForegroundColor DarkGray }
    Read-Host "`nPresiona Enter para cerrar"
    exit $codigo
}

function Invoke-Modulo([string]$clave, [scriptblock]$accion, [switch]$Programa) {
    # Ejecuta un modulo o programa y deja su estado (ok / aviso / error) para el reporte
    $e0 = $script:Errores; $a0 = $script:Avisos
    & $accion
    $estado = if ($script:Errores -gt $e0) { 'error' } elseif ($script:Avisos -gt $a0) { 'aviso' } else { 'ok' }
    if ($Programa) { $script:EstadoProgramas[$clave] = $estado } else { $script:EstadoModulos[$clave] = $estado }
}

# ------------------------------------------------------------------ valores y JSON
function Valor($x, $porDefecto) { if ($null -eq $x -or ($x -is [string] -and $x -eq '')) { $porDefecto } else { $x } }

function Leer-Json([string]$ruta) {
    # UTF-8 con o sin BOM. Lanza un error con el nombre del archivo si esta mal escrito.
    try { $txt = [IO.File]::ReadAllText($ruta) } catch { throw "No se pudo leer ${ruta}: $($_.Exception.Message)" }
    try { $obj = $txt | ConvertFrom-Json } catch { throw "$ruta esta mal escrito (JSON): $($_.Exception.Message)" }
    return $obj
}

function Get-PropiedadTexto($obj, [string]$nombre) {
    # Lee una propiedad cuyo nombre puede tener "\" (ej. cuentas."DOMINIO\usuario"); sin distinguir mayusculas
    if ($null -eq $obj) { return $null }
    $p = $obj.PSObject.Properties[$nombre]
    if ($p) { return $p.Value }
    return $null
}

function Escribir-Utf8([string]$ruta, [string]$texto) {
    [IO.File]::WriteAllText($ruta, $texto, (New-Object Text.UTF8Encoding $false))
}

# ------------------------------------------------------------------ comodines
function Expandir([string]$texto, $ctx) {
    # {SALA} {SALA_NOMBRE} {EQUIPO} {NOMBRE} {PREFIJO} {TIPO_EQUIPO} {TECNICO} {DOMINIO} {PROGRAMA} {SALA_DIR}
    # y variables de entorno (%ProgramFiles%...)
    if ($null -eq $texto) { return $null }
    $r = $texto
    if ($ctx) { foreach ($k in $ctx.Keys) { $r = $r.Replace("{$k}", [string]$ctx[$k]) } }
    return [Environment]::ExpandEnvironmentVariables($r)
}

function Get-Serie {
    $s = try { ((Get-CimInstance Win32_BIOS -ErrorAction Stop).SerialNumber -replace '[^\w-]', '') } catch { '' }
    if (-not $s) { $s = $env:COMPUTERNAME }
    return $s
}

# ------------------------------------------------------------------ netsh
function Invoke-Netsh([string]$argumentos) {
    # Lee la salida de netsh en UTF-8 (asi las tildes no salen como simbolos) y quita el aviso de "permiso
    # de ubicacion" de Windows 11, que no afecta. Devuelve codigo y texto.
    $prev = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = [Text.Encoding]::UTF8
        $salida = cmd /c "netsh $argumentos 2>&1"
        $codigo = $LASTEXITCODE
    } finally { [Console]::OutputEncoding = $prev }
    $texto = ($salida | Where-Object { $_.Trim() -and $_ -notmatch 'ubicaci|location|ms-settings|logotipo|URI de|Para abrir|O bien|start ms-' }) -join ' '
    [pscustomobject]@{ Codigo = $codigo; Texto = $texto.Trim() }
}
