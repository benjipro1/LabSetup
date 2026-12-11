<#
    Diagnostico.ps1  -  SOLO LECTURA, no cambia nada en el equipo. Se ejecuta con DIAGNOSTICO.bat.
    Junta en un archivo lo necesario para investigar un problema: Deep Freeze, antivirus, Office, NetSupport,
    programas extra de la sala, apagados recientes y eventos de Windows Installer.
    Resultado: logs\Sala<id>\diagnostico\diag_<EQUIPO>_<fecha>.txt
#>
$BASE = Split-Path $PSScriptRoot -Parent
foreach ($m in 'Comun', 'Config', 'Instalador') { . (Join-Path $PSScriptRoot "modulos\$m.ps1") }
$esAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $esAdmin) {
    Start-Process powershell.exe -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    exit
}

trap {
    Write-Host "`nERROR INESPERADO en el diagnostico: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host "Linea $($_.InvocationInfo.ScriptLineNumber): $("$($_.InvocationInfo.Line)".Trim())" -ForegroundColor DarkGray
    Read-Host "`nPresiona Enter para cerrar"
    exit 1
}

# Carpeta por sala: el nombre del equipo dice la sala (prefijo de salas\*\sala.json)
$script:Cfg = $null; $sala = $null
try { $script:Cfg = Leer-Configuracion $BASE; $det = Get-SalaDeEquipo $env:COMPUTERNAME; if ($det) { $sala = $det.Sala } } catch {}
$dirDiag = Join-Path $BASE "logs\$(if ($sala) { "Sala$($sala.Id)" } else { 'SinSala' })\diagnostico"New-Item -ItemType Directory -Force $dirDiag | Out-Null
$out = "$dirDiag\diag_$($env:COMPUTERNAME)_$(Get-Date -Format yyyyMMdd_HHmmss).txt"
function T($titulo) { "`r`n==================== $titulo ====================" }

& {
    T "EQUIPO"
    "Nombre: $env:COMPUTERNAME   Fecha: $(Get-Date)"
    $dfc = @("$env:WINDIR\SysWOW64\DFC.exe", "$env:WINDIR\System32\DFC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($dfc) { $p = Start-Process $dfc -ArgumentList "get /ISFROZEN" -Wait -PassThru -WindowStyle Hidden; "Deep Freeze: " + $(if ($p.ExitCode -eq 1) { "CONGELADO" } else { "descongelado (codigo $($p.ExitCode))" }) }
    else { "Deep Freeze: DFC.exe no encontrado" }

    "Ultimo arranque: $((Get-CimInstance Win32_OperatingSystem).LastBootUpTime)"
    "client32.exe existe: $(Test-Path "${env:ProgramFiles(x86)}\NetSupport\NetSupport School\client32.exe")"

    T "ANTIVIRUS (las herramientas de control remoto a veces se detectan como amenaza)"
    Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct -ErrorAction SilentlyContinue | ForEach-Object { "Antivirus: $($_.displayName)" }
    try {
        $det = Get-MpThreatDetection -ErrorAction Stop | Sort-Object InitialDetectionTime -Descending | Select-Object -First 15
        if ($det) {
            $amenazas = @{}; Get-MpThreat -ErrorAction SilentlyContinue | ForEach-Object { $amenazas[[string]$_.ThreatID] = $_.ThreatName }
            $det | ForEach-Object { "$($_.InitialDetectionTime)  $($amenazas[[string]$_.ThreatID])  accion=$($_.ActionSuccess)  $($_.Resources -join ' | ')" }
        } else { "Defender: sin detecciones" }
    } catch { "Defender: no disponible ($($_.Exception.Message))" }

    T "APAGADOS / REINICIOS RECIENTES"
    Get-WinEvent -FilterHashtable @{ LogName = 'System'; Id = 1074, 6008, 41 } -MaxEvents 8 -ErrorAction SilentlyContinue |
        ForEach-Object { "$($_.TimeCreated)  [$($_.Id)]  $(($_.Message -split "`n")[0])" }

    T "DEEP FREEZE / FARONICS CLOUD AGENT"
    Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
        Where-Object DisplayName -match 'Faronics|Deep ?Freeze|Cloud Agent' | ForEach-Object { "Instalado: $($_.DisplayName)  v$($_.DisplayVersion)  ($($_.InstallDate))" }
    Get-CimInstance Win32_Service | Where-Object { $_.Name -match 'Faronics|DeepFreeze|DF|FWA|Cloud' -or $_.PathName -match 'Faronics' } |
        ForEach-Object { "Servicio: $($_.Name)  [$($_.State) / $($_.StartMode)]  $($_.PathName)" }
    foreach ($c in "$env:ProgramData\Faronics", "${env:ProgramFiles(x86)}\Faronics", "$env:ProgramFiles\Faronics") {
        if (Test-Path $c) {
            "Carpeta: $c"
            Get-ChildItem $c -Recurse -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 25 |
                ForEach-Object { "   {0}  {1,10} bytes  {2}" -f $_.LastWriteTime.ToString('dd-MM HH:mm'), $_.Length, $_.FullName.Substring($c.Length) }
            $logs = Get-ChildItem $c -Recurse -File -Include '*.log', '*.txt' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 2
            foreach ($lg in $logs) { "`r`n   --- ultimas lineas de $($lg.FullName) ---"; Get-Content $lg.FullName -Tail 40 -ErrorAction SilentlyContinue | ForEach-Object { "   $_" } }
        } else { "(no existe) $c" }
    }
    "Instaladores temporales de Deep Freeze/Faronics:"
    Get-ChildItem C:\Users\*\AppData\Local\Temp, "$env:WINDIR\Temp" -File -ErrorAction SilentlyContinue |
        Where-Object Name -match 'DeepFreeze|Faronics|DF.*\.exe|Lab\d{3}_' | ForEach-Object { "   $($_.LastWriteTime.ToString('dd-MM HH:mm'))  $($_.FullName)" }
    "Eventos de instalacion (MsiInstaller: Faronics y NetSupport, ultimos 15 de 7 dias):"
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; StartTime = (Get-Date).AddDays(-7) } -MaxEvents 3000 -ErrorAction SilentlyContinue |
        Where-Object { $_.ProviderName -match 'Faronics|DeepFreeze' -or ($_.ProviderName -eq 'MsiInstaller' -and $_.Message -match 'Faronics|Deep Freeze|Agent|NetSupport') } |
        Select-Object -First 15 | ForEach-Object { "   $($_.TimeCreated)  [$($_.ProviderName) $($_.Id)]  $(($_.Message -split "`n")[0])" }
    "Salida a internet (HTTPS 443):"
    foreach ($h in 'www.faronics.com', 'www.microsoft.com') {
        $tcp = New-Object Net.Sockets.TcpClient
        $ok = try { $tcp.ConnectAsync($h, 443).Wait(3000) -and $tcp.Connected } catch { $false } finally { $tcp.Close() }
        "   $h : $(if ($ok) { 'OK' } else { 'SIN RESPUESTA' })"
    }

    T "OFFICE Y PROJECT (licencias)"
    $c2r = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Office\ClickToRun\Configuration' -ErrorAction SilentlyContinue
    "Productos instalados (Click-to-Run): $($c2r.ProductReleaseIds)"
    "Version: $($c2r.VersionToReport)   Canal: $($c2r.UpdateChannel)"
    $ospp = @("$env:ProgramFiles\Microsoft Office\Office16\OSPP.VBS", "${env:ProgramFiles(x86)}\Microsoft Office\Office16\OSPP.VBS") |
            Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($ospp) {
        $txt = cscript //nologo "$ospp" /dstatus | Out-String
        foreach ($bloque in ($txt -split '-{20,}')) {
            if ($bloque -notmatch 'LICENSE NAME:\s*(.+)') { continue }
            ""
            foreach ($campo in 'LICENSE NAME', 'LICENSE DESCRIPTION', 'LICENSE STATUS', 'ERROR CODE', 'ERROR DESCRIPTION', 'REMAINING GRACE', 'Last 5 characters of installed product key', 'KMS machine name') {
                if ($bloque -match "$campo[^:]*:\s*(.+)") { "   {0,-22}: {1}" -f ($campo -replace 'Last 5 characters of installed product key', 'Clave (ultimos 5)'), $Matches[1].Trim() }
            }
        }
    } else { "OSPP.VBS no encontrado" }

    T "SALA Y PROGRAMAS EXTRA"
    if ($sala) {
        "Sala $($sala.Id) - $($sala.Nombre)  (prefijo $($sala.Prefijo), configurada por $($sala.ConfiguradaPor))"
        foreach ($p in $sala.Programas) {
            try {
                $prog = Get-Programa $p.Id
                $v = Test-ProgramaVerificado $prog
                "  $($prog.Nombre) [$($prog.Tipo), $($p.AplicaA)]: $(if ($v -eq $true) { 'instalado' } elseif ($v -eq $false) { 'NO instalado' } else { 'sin regla de verificacion' })"
            } catch { "  $($p.Id): $($_.Exception.Message)" }
        }
    } else { "El nombre $env:COMPUTERNAME no corresponde a ninguna sala del pendrive" }

    T "NETSUPPORT: PROGRAMA INSTALADO"
    Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
        Where-Object DisplayName -match 'NetSupport' | Format-List DisplayName, DisplayVersion, InstallLocation, InstallDate | Out-String

    T "SERVICIOS Y PROCESOS client32"
    Get-CimInstance Win32_Service | Where-Object { $_.PathName -match 'client32|NetSupport' } | Format-List Name, DisplayName, State, StartMode, PathName | Out-String
    Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'client32|runplugin|NSS' } | Format-List Name, ProcessId, CommandLine | Out-String

    T "REGISTRO (Productive Computer Insight / NetSupport)"
    foreach ($raiz in 'HKLM:\SOFTWARE\WOW6432Node\Productive Computer Insight', 'HKLM:\SOFTWARE\Productive Computer Insight',
                      'HKLM:\SOFTWARE\WOW6432Node\NetSupport Ltd', 'HKLM:\SOFTWARE\NetSupport Ltd') {
        if (Test-Path $raiz) {
            Get-ChildItem $raiz -Recurse -ErrorAction SilentlyContinue | ForEach-Object {
                "[$($_.Name)]"
                $k = $_
                $k.GetValueNames() | ForEach-Object { "   $_ = $($k.GetValue($_))" }
            }
        } else { "(no existe) $raiz" }
    }

    T "ARCHIVOS .ini / .lic DE NETSUPPORT"
    $carpetas = @("${env:ProgramFiles(x86)}\NetSupport", "$env:ProgramFiles\NetSupport", "$env:ProgramData\NetSupport", "$env:WINDIR")
    $archivos = foreach ($c in $carpetas) {
        if (Test-Path $c) {
            if ($c -eq $env:WINDIR) {
                Get-ChildItem "$c\*" -Include 'client32*.ini', 'NSS*.ini', 'NSM*.ini' -File -ErrorAction SilentlyContinue
            } else {
                Get-ChildItem $c -Recurse -Include '*.ini', '*.lic', '*.cfg' -File -ErrorAction SilentlyContinue   # incluye config del Tutor
            }
        }
    }
    foreach ($a in $archivos) {
        "`r`n--- $($a.FullName)  ($($a.Length) bytes, modificado $($a.LastWriteTime))"
        if ($a.Extension -eq '.ini' -and $a.Length -lt 20000) { Get-Content $a.FullName | ForEach-Object { "   $_" } }
    }

    T "CARPETA DE INSTALACION (listado completo)"
    Get-ChildItem "${env:ProgramFiles(x86)}\NetSupport\NetSupport School" -File -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | ForEach-Object { "{0,-40} {1,10} bytes  {2}" -f $_.Name, $_.Length, $_.LastWriteTime }

    T "TUTOR: CONFIGURACION POR USUARIO (perfiles de C:\Users)"
    foreach ($perfil in Get-ChildItem C:\Users -Directory -ErrorAction SilentlyContinue) {
        foreach ($sub in 'AppData\Roaming', 'AppData\Local') {
            $c = Join-Path $perfil.FullName $sub
            Get-ChildItem $c -Directory -Filter 'NetSupport*' -ErrorAction SilentlyContinue | ForEach-Object {
                Get-ChildItem $_.FullName -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
                    "`r`n--- $($_.FullName)  ($($_.Length) bytes, modificado $($_.LastWriteTime))"
                    if ($_.Extension -in '.ini', '.cfg', '.txt', '.xml' -and $_.Length -lt 20000) { Get-Content $_.FullName | ForEach-Object { "   $_" } }
                }
            }
        }
    }

    T "TUTOR: REGISTRO DE LOS USUARIOS CON SESION CARGADA"
    New-PSDrive -Name HKU -PSProvider Registry -Root HKEY_USERS -ErrorAction SilentlyContinue | Out-Null
    foreach ($u in Get-ChildItem HKU:\ -ErrorAction SilentlyContinue) {
        foreach ($r in 'Software\NetSupport Ltd', 'Software\WOW6432Node\NetSupport Ltd', 'Software\Productive Computer Insight') {
            $k = "HKU:\$($u.PSChildName)\$r"
            if (Test-Path $k) {
                Get-ChildItem $k -Recurse -ErrorAction SilentlyContinue | ForEach-Object {
                    "[$($_.Name)]"; $kk = $_; $kk.GetValueNames() | ForEach-Object { "   $_ = $($kk.GetValue($_))" }
                }
            }
        }
    }
} *>&1 | Out-File $out -Encoding UTF8

Write-Host "`nDiagnostico guardado en:`n  $out" -ForegroundColor Green
Read-Host "`nPresiona Enter para cerrar"
