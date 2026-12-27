<#
    LabSetup.ps1 - motor de LabSetup: configura un PC de sala recien clonado segun la sala elegida.
    Se ejecuta con INICIAR.bat desde el pendrive (pide permisos de administrador solo).
    https://github.com/benjipro1/LabSetup  -  formato de datos en docs/formato-datos.md

    [1] FASE 1  red de la sala -> nombre (prefijo + numero) -> dominio (opcional) -> reinicio
    [2] FASE 2  Autologon -> NetSupport -> Office -> programas extra -> Deep Freeze (o reinicio)
    [3] FASE 3  verifica el equipo (activa Office si falta y el equipo esta descongelado)
    [4] Comprobar el pendrive (no cambia el equipo; tambien con COMPROBAR.bat, sin admin)
    -ProbarConexion [-Url <direccion>]: prueba la conexion con el dashboard (PROBAR-CONEXION.bat, sin admin)

    Estructura del pendrive:  <letra>:\LabSetup\{INICIAR.bat, motor\, config\, programas\, salas\, logs\}
#>
param([switch]$Comprobar, [switch]$ProbarConexion, [string]$Url)

$script:Version = '2.1.0'
$BASE = Split-Path $PSScriptRoot -Parent

foreach ($m in 'Comun', 'Config', 'Registro', 'Red', 'Instalador', 'NetSupport', 'Office', 'DeepFreeze', 'Fases') {
    . (Join-Path $PSScriptRoot "modulos\$m.ps1")
}

# --- Configuracion del pendrive (antes de pedir admin: si algo falta, se avisa enseguida) ---
try { Completar-Pendrive $BASE; $script:Cfg = Leer-Configuracion $BASE }
catch {
    Write-Host "`nNo se pudo leer la configuracion del pendrive:" -ForegroundColor Red
    Write-Host "  $($_.Exception.Message)" -ForegroundColor Red
    Write-Host "`nVuelve a preparar el pendrive o revisalo con COMPROBAR.bat." -ForegroundColor Yellow
    Read-Host "Enter para salir"
    exit 1
}

if ($Comprobar) {
    Comprobar-Pendrive
    Read-Host "`nPresiona Enter para cerrar"
    exit $(if ($script:Errores) { 1 } else { 0 })
}
if ($ProbarConexion) {
    Probar-Conexion $Url
    exit $(if ($script:Errores) { 1 } else { 0 })
}

# --- Auto-elevacion ---
$esAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $esAdmin) {
    Start-Process powershell.exe -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    exit
}

Iniciar-Registro

# --- Error inesperado: en vez de cerrarse la ventana, explica que paso y archiva el registro en errores\ ---
trap {
    $e = $_
    Write-Host ""
    Write-Host "  ================================================================" -ForegroundColor Red
    Write-Host "   ERROR INESPERADO - el motor se detuvo" -ForegroundColor Red
    Write-Host "  ================================================================" -ForegroundColor Red
    Write-Host "   Paso   : $script:PasoActual" -ForegroundColor Red
    Write-Host "   Error  : $($e.Exception.Message)" -ForegroundColor Red
    Write-Host "   Linea  : $($e.InvocationInfo.ScriptName | Split-Path -Leaf):$($e.InvocationInfo.ScriptLineNumber)  ->  $("$($e.InvocationInfo.Line)".Trim())" -ForegroundColor DarkGray
    Write-Host ""
    Write-Host "   Que hacer: $(Explicar-Error $e.Exception.Message)" -ForegroundColor Yellow
    $script:Errores++
    Anotar-Paso 'error' "Error inesperado: $($e.Exception.Message)"
    Quitar-Marca
    try { Limpiar } catch {}
    Archivar-Log $true
    Write-Host "   Registro : $script:LogFinal" -ForegroundColor Yellow
    Read-Host "`nPresiona Enter para cerrar"
    exit 1
}

function Explicar-Error([string]$msg) {
    switch -Regex ($msg) {
        'denegado|denied|no autorizado|unauthorized' { return "Permisos insuficientes o el antivirus bloqueo la accion. Revisa que la ventana sea de Administrador y ejecuta DIAGNOSTICO.bat." }
        'no se encuentra|cannot find|could not find|no existe|does not exist' { return "Falta un archivo o se retiro el pendrive. Revisa el pendrive con COMPROBAR.bat." }
        # Antes que la red: el mensaje de Windows sobre "acceso de invitados" tambien menciona la red
        'invitado|guest' { return "El equipo hablo con un servidor que no es el controlador de dominio (DNS con IP equivocada). No es la clave: reinicia y repite." }
        # Palabras completas: "credenciales" contiene "red"
        '\b(red|network|RPC|servidor|server|dominio|domain|timeout)\b|tiempo de espera|timed? out' { return "Problema de red o de dominio. Revisa la red de la sala y vuelve a intentar." }
        'contrase|password|credencial|credential|logon|inicio de sesi' { return "Usuario o contrasena incorrectos. Si la clave es la de siempre, puede ser el DNS (IP equivocada del controlador): reinicia y repite." }
        'en uso|being used|in use' { return "Un archivo esta en uso por otro programa. Reinicia el equipo y vuelve a intentar." }
        default { return "Error no previsto. Pasa el registro (carpeta logs del pendrive) a quien mantenga LabSetup." }
    }
}

Revisar-Corte

# ============================== MENU ==============================
Clear-Host
$cs  = Get-CimInstance Win32_ComputerSystem
$det = Get-SalaDeEquipo $env:COMPUTERNAME
# Sugerencia: nombre que no es de ninguna sala -> 1; congelado -> 3; falta unirlo al dominio -> 1; profesor con
# NetSupport -> 3; si no -> 2
$sug = if (-not $det) { '1' }
       elseif (Test-Congelado) { '3' }
       elseif ($det.Sala.Dominio.Unir -and -not $cs.PartOfDomain) { '1' }
       elseif ((Test-EsProfesor $det.Sala $det.Numero) -and (Test-Path "${env:ProgramFiles(x86)}\NetSupport\NetSupport School")) { '3' }
       else { '2' }
Write-Host "===============================================" -ForegroundColor Cyan
Write-Host "  LabSetup $script:Version - configuracion de salas" -ForegroundColor Cyan
Write-Host "===============================================" -ForegroundColor Cyan
Write-Host "  Equipo : $env:COMPUTERNAME$(if ($det) { "  (sala $($det.Sala.Id), equipo $($det.Numero))" })"
Write-Host "  Dominio: $(if ($cs.PartOfDomain) { $cs.Domain } else { 'no (grupo de trabajo)' })"
Write-Host "  Sesion : $($cs.UserName)"
Write-Host "  Pendrive de: $($script:Cfg.Tecnico)   Salas en el pendrive: $(@($script:Cfg.Salas).Count)"
if ($script:Cfg.Problemas.Count) { Write-Host "  [!] El pendrive tiene $($script:Cfg.Problemas.Count) problema(s): usa la opcion 4 para verlos." -ForegroundColor Yellow }
Write-Host ""
Write-Host "  [1] Fase 1 - Red, nombre y dominio (reinicia)"
Write-Host "  [2] Fase 2 - Cuentas, NetSupport, Office, programas y Deep Freeze (reinicia)"
Write-Host "  [3] Verificar equipo (despues del reinicio; activa Office si falta y esta descongelado)"
Write-Host "  [4] Comprobar el pendrive (no cambia el equipo)"
Write-Host "  [0] Salir"
$op = (Read-Host "`nOpcion [Enter = $sug]").Trim()
if (-not $op) { $op = $sug }

if ($op -in '1', '2', '3') { Elegir-Operador }
switch ($op) {
    '1' { Fase1 }
    '2' { Fase2 }
    '3' { Fase3 }
    '4' { Cancelar-Registro; Comprobar-Pendrive; Read-Host "`nPresiona Enter para cerrar"; exit 0 }
    default { Cancelar-Registro; exit 0 }
}
