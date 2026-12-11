<#
    verificar-publico.ps1 - Revisa que no entren datos privados al repositorio (que es publico).

    Uso:
        tools\verificar-publico.ps1            revisa todos los archivos del repo (versionados y nuevos no ignorados)
        tools\verificar-publico.ps1 -Staged    revisa solo lo preparado para el commit (lo usa el hook pre-commit)

    Reglas:
      1) Textos de tools\textos-prohibidos.txt (uno por linea, sin distinguir mayusculas; # = comentario).
         Ese archivo NO se versiona: cada desarrollador pone ahi los nombres reales de su lugar de trabajo
         (dominio, redes, cuentas, nombres de equipos...). Formato en tools\textos-prohibidos.ejemplo.txt.
      2) Reglas fijas: archivos de secretos, IPv4 privadas completas, claves de producto con formato
         XXXXX-XXXXX-XXXXX-XXXXX-XXXXX (salvo las de relleno, solo X), correos fuera de dominios de ejemplo.
    Sale con codigo 1 si encuentra algo.
#>
param([switch]$Staged)
$ErrorActionPreference = 'Stop'
$raiz = (git rev-parse --show-toplevel 2>$null)
if (-not $raiz) { Write-Host "No es un repositorio Git" -ForegroundColor Red; exit 1 }
$raiz = $raiz -replace '/', '\'

# --- Reglas ---
$listaPrivada = Join-Path $raiz 'tools\textos-prohibidos.txt'
$prohibidos = @()
if (Test-Path $listaPrivada) {
    $prohibidos = @(Get-Content $listaPrivada -Encoding UTF8 | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') })
} else {
    Write-Host "[!] Falta tools\textos-prohibidos.txt: solo se aplican las reglas fijas." -ForegroundColor Yellow
}
$reglas = @(
    @{ Nombre = 'IPv4 privada';        Patron = '\b(10\.\d{1,3}|192\.168|172\.(1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}\b' },
    @{ Nombre = 'Clave de producto';   Patron = '\b(?!(?:X{5}-){4}X{5})[A-Z0-9]{5}(-[A-Z0-9]{5}){4}\b' },
    @{ Nombre = 'Correo electronico';  Patron = '[\w.+-]+@(?!ejemplo\.|example\.|noreply\.|users\.noreply\.github\.com)[\w-]+\.[\w.]+' }
)
$archivosProhibidos = '(^|/)(secretos\.json|tecnico\.json|textos-prohibidos\.txt|CLAUDE\.local\.md)$'
# Archivos donde las reglas fijas no aplican (documentan las propias reglas)
$exentosReglasFijas = '^tools/verificar-publico\.ps1$'

# --- Archivos a revisar ---
Push-Location $raiz
try {
    if ($Staged) { $archivos = @(git diff --cached --name-only --diff-filter=ACMR) }
    else         { $archivos = @(git ls-files) + @(git ls-files --others --exclude-standard) | Select-Object -Unique }
} finally { Pop-Location }

function Get-Contenido([string]$ruta) {
    # Lo que va al commit (indice) con -Staged; si no, el archivo en disco. Devuelve $null si es binario.
    if ($Staged) {
        $psi = New-Object Diagnostics.ProcessStartInfo 'git', "show `":$ruta`""
        $psi.WorkingDirectory = $raiz; $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true
        $p = [Diagnostics.Process]::Start($psi)
        $ms = New-Object IO.MemoryStream
        $p.StandardOutput.BaseStream.CopyTo($ms); $p.WaitForExit()
        $bytes = $ms.ToArray()
    } else {
        $bytes = [IO.File]::ReadAllBytes((Join-Path $raiz $ruta))
    }
    if ($bytes.Length -gt 0 -and [Array]::IndexOf($bytes, [byte]0) -ge 0) { return $null }
    return [Text.Encoding]::UTF8.GetString($bytes)
}

$hallazgos = New-Object Collections.Generic.List[string]
foreach ($a in $archivos) {
    if (-not $a) { continue }
    if ($a -match $archivosProhibidos) { $hallazgos.Add("$a : archivo privado (no debe versionarse)"); continue }
    foreach ($t in $prohibidos) {
        if ($a.IndexOf($t, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $hallazgos.Add("$a : el NOMBRE del archivo contiene un texto prohibido ('$t')") }
    }
    $texto = Get-Contenido $a
    if ($null -eq $texto) { continue }
    $lineas = $texto -split "`r?`n"
    for ($i = 0; $i -lt $lineas.Count; $i++) {
        $l = $lineas[$i]
        foreach ($t in $prohibidos) {
            if ($l.IndexOf($t, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $hallazgos.Add("${a}:$($i+1) : texto prohibido '$t'") }
        }
        if ($a -match $exentosReglasFijas) { continue }
        foreach ($r in $reglas) {
            if ($l -cmatch $r.Patron) { $hallazgos.Add("${a}:$($i+1) : $($r.Nombre) ('$($Matches[0])')") }
        }
    }
}

if ($hallazgos.Count) {
    Write-Host "`nverificar-publico: se encontraron datos que no pueden ir al repositorio publico:" -ForegroundColor Red
    $hallazgos | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    Write-Host "`nQuitalos (o muevelos a los JSON del pendrive) y vuelve a intentar." -ForegroundColor Yellow
    exit 1
}
Write-Host "verificar-publico: OK ($($archivos.Count) archivo(s) revisados, $($prohibidos.Count) texto(s) privados en la lista)" -ForegroundColor Green
exit 0
