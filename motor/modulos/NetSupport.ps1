# NetSupport.ps1 - modulo NetSupport School (alumno con sala, Tutor en el PC del profesor).
#   programas\netsupport\Setup.exe, CKSINI.exe, plantilla-client32u.ini, plantilla-client32.ini
#   salas\Sala<id>\archivos\netsupport\client32u.ini + client32.ini   (generados con CKSINI)
#   licencia en secretos.json -> netsupport { licenciatario, serie, maxClientes, codigoAutorizacion }
#
# Hallazgos (no re-investigar):
# - NetSupport School 14 lee client32u.ini (UsernamesU=). Sin el, el alumno queda en la sala "Eval".
# - La primera linea de los .ini es un checksum propietario: solo CKSINI.exe o el Configurador lo generan.
# - Setup.exe puede volver ANTES que el MSI que lanza, y a veces no lo lanza (Windows recien actualizado).
# - NO iniciar el servicio del alumno desde el script: el EDR corporativo cortaba el proceso justo ahi.
#   Queda detenido y en automatico, y arranca con el reinicio final.

function Get-DirNetSupport { Join-Path $script:Cfg.DirProgramas 'netsupport' }

function Get-LicenciaNSS {
    $l = $script:Cfg.Secretos.netsupport
    if (-not $l) { return $null }
    $lic = [pscustomobject]@{
        Licensee = [string]$l.licenciatario; Serial = [string]$l.serie
        Max      = [string]$l.maxClientes;   Auth   = [string]$l.codigoAutorizacion
    }
    if ($lic.Licensee -and $lic.Serial -and $lic.Max -and $lic.Auth) { return $lic }
    return $null
}

function Get-DirInstalacionNSS([bool]$profesor) {
    $dirs = @("${env:ProgramFiles(x86)}\NetSupport\NetSupport School", "$env:ProgramFiles\NetSupport\NetSupport School")
    # Alumno: client32.exe. Profesor: basta con que el programa este instalado (el Tutor no usa client32).
    if ($profesor) { $dirs | Where-Object { Test-Path "$_\*.exe" } | Select-Object -First 1 }
    else           { $dirs | Where-Object { Test-Path "$_\client32.exe" } | Select-Object -First 1 }
}

function Instalar-NetSupport($sala, [bool]$profesor) {
    $roomSpec = $sala.NetSupport.RoomSpec
    Paso $(if ($profesor) { "NetSupport School (TUTOR, sala $roomSpec)" } else { "NetSupport School (alumno, sala $roomSpec)" })
    $setup = Join-Path (Get-DirNetSupport) 'Setup.exe'
    $componentes = if ($profesor) { "TUTOR=1 DESKTOPSHORTCUT=1" } else { "STUDENT=1 CONFIGURATOR=1" }
    $dir = Get-DirInstalacionNSS $profesor

    if ($dir) {
        OK "Ya estaba instalado en $dir"
        if ($profesor) { Aviso "Si la imagen traia NetSupport de ALUMNO, este PC no tendra Tutor: revisa que abra 'NetSupport School Tutor'." }
    } else {
        if (-not (Test-Path $setup)) { Falla "No esta $setup"; return }
        $lic = Get-LicenciaNSS
        if (-not $lic) { Falla "Falta la licencia de NetSupport en secretos.json (netsupport: licenciatario, serie, maxClientes, codigoAutorizacion)"; return }
        Write-Host "  Licencia: $($lic.Licensee) / $($lic.Serial) / $($lic.Max) clientes"

        # NSM_EVAL=0 = registrada (equivale a cambiar "30 Day Registration" por "Register" en el asistente).
        # Log detallado de Windows Installer en C:\Windows\Temp (ruta sin espacios); se borra al final.
        $msiLog = "$env:WINDIR\Temp\nss_msi_$(Get-Date -Format HHmmss).log"
        $script:Temporales.Add($msiLog)
        $msi = "/qn NSM_EVAL=0 NSM_LICENCEE=$($lic.Licensee) NSM_SERIALNO=$($lic.Serial) NSM_MAXCLIENTS=$($lic.Max) NSM_AUTHCODE=$($lic.Auth) $componentes REBOOT=ReallySuppress /L*v $msiLog"
        Esperar-InstaladorMSI
        $inicio = Get-Date
        Write-Host "  Instalando en silencio (puede tardar un par de minutos)..."
        $p = Start-Process $setup -ArgumentList "/S /v`"$msi`"" -Wait -PassThru
        if ($p.ExitCode -eq 1618) {
            Aviso "Codigo 1618: otra instalacion estaba en curso. Se espera y se reintenta una vez."
            Esperar-InstaladorMSI
            $p = Start-Process $setup -ArgumentList "/S /v`"$msi`"" -Wait -PassThru
        }
        # Se espera mientras Windows Installer siga ocupado (hasta 10 min). Si no hubo ninguna instalacion
        # (Setup.exe devolvio 0 sin lanzar el MSI), se espera a que Windows quede libre y se reintenta 1 vez.
        for ($vuelta = 1; $vuelta -le 2; $vuelta++) {
            $dir = Get-DirInstalacionNSS $profesor
            for ($i = 0; -not $dir -and $i -lt 200; $i++) {
                if ($i -ge 20 -and -not (Test-MSIOcupado)) { break }   # 1 min minimo; luego, solo si el MSI sigue trabajando
                if ($i % 10 -eq 0) { Write-Host "  esperando a que termine el instalador... ($($i*3)s)" }
                Start-Sleep -Seconds 3
                $dir = Get-DirInstalacionNSS $profesor
            }
            $res = Get-ResultadoMSI $inicio $msiLog 'NetSupport'
            if ($dir -or $null -ne $res.Estado -or $vuelta -eq 2) { break }
            Aviso "La instalacion silenciosa no llego a ejecutarse (Setup.exe codigo $($p.ExitCode)). Se espera a Windows y se reintenta..."
            Esperar-InstaladorMSI
            Start-Sleep -Seconds 20
            $inicio = Get-Date
            $p = Start-Process $setup -ArgumentList "/S /v`"$msi`"" -Wait -PassThru
        }

        if ($p.ExitCode -in 0, 3010, 1641 -and $dir) {
            OK "Instalado y registrado (codigo $($p.ExitCode))"
        } else {
            if ($null -eq $res.Estado) {
                Aviso "La instalacion silenciosa no llego a ejecutarse (Windows Installer no registro nada): bloqueada?"
            } elseif ($res.Estado -in 0, 3010) {
                Aviso "Windows Installer dice que NetSupport se instalo BIEN, pero client32.exe NO esta."
                Aviso "Lo mas probable: el antivirus lo elimino al arrancar el alumno. Informar al administrador del antivirus."
            } else {
                Aviso "La instalacion silenciosa FALLO: Windows Installer devolvio el estado $($res.Estado)"
            }
            $res.Lineas | ForEach-Object { Info $_ }
            # Plan B: asistente normal, con los datos a la vista. El codigo de autorizacion se muestra en
            # pantalla pero NO queda en el registro.
            Aviso "Se abre el asistente normal (codigo de Setup.exe: $($p.ExitCode))."
            Write-Host ""
            Write-Host "  Continuar -> cambiar '30 Day Registration' por 'Register' y completar:" -ForegroundColor White
            Write-Host "     Licensee (Licenciatario) : $($lic.Licensee)" -ForegroundColor White
            Write-Host "     Serial Number            : $($lic.Serial)"   -ForegroundColor White
            Write-Host "     Maximum Clients          : $($lic.Max)"      -ForegroundColor White
            Write-Secreto "     Authorisation Code       : $($lic.Auth)"
            Write-Host "  Instalar solo el componente $(if ($profesor) { 'Tutor (profesor)' } else { 'Student (alumno)' })." -ForegroundColor White
            Start-Process $setup -Wait
            $dir = Get-DirInstalacionNSS $profesor
            if ($dir) { OK "Instalado con el asistente" } else { Falla "NetSupport no quedo instalado"; return }
        }
    }

    if ($profesor) {
        Aviso "Sala del Tutor: se asocia A MANO -> abrir el Tutor y conectarlo a la sala $roomSpec."
    } else {
        Configurar-SalaNetSupport $dir $sala
    }
}

function Ejecutar-CKSINI([string]$tmp, $lineas, [string]$roomSpec) {
    # Escribe los .ini (nombre -> lineas) con esa sala en $tmp y deja que CKSINI calcule su checksum.
    # Devuelve nombre -> lineas ya con el checksum en la primera, o $null si CKSINI no termina.
    foreach ($n in $lineas.Keys) {
        $l = @($lineas[$n]) -replace '^RoomSpec=.*$', "RoomSpec=$(if ($roomSpec) { $roomSpec } else { Get-RoomSpec $lineas[$n] })"
        $l[0] = '0x00000000'
        [IO.File]::WriteAllLines("$tmp\$n", [string[]]$l, [Text.Encoding]::ASCII)
    }
    $p = Start-Process "$tmp\CKSINI.exe" -WorkingDirectory $tmp -PassThru -WindowStyle Hidden
    if (-not $p.WaitForExit(30000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; return $null }
    $r = @{}
    foreach ($n in $lineas.Keys) { $r[$n] = [IO.File]::ReadAllLines("$tmp\$n") }
    return $r
}

function Get-RoomSpec($lineas) { foreach ($l in $lineas) { if ($l -match '^RoomSpec=(.*)$') { return $Matches[1].Trim() } } }

function Generar-IniNetSupport($sala) {
    # La sala no trae sus .ini (el dashboard no puede generarlos: solo CKSINI.exe calcula su checksum). Se hacen aqui a
    # partir de las plantillas y se guardan en la carpeta de la sala, para que los demas PCs ya los encuentren listos.
    # Antes se comprueba que CKSINI reproduzca el checksum de las plantillas: con otra version de NetSupport no calzaria.
    # Devuelve nombre -> ruta de los que se generaron.
    $dirNss = Get-DirNetSupport
    $plantillas = [ordered]@{}
    foreach ($n in 'client32u.ini', 'client32.ini') {
        $f = Join-Path $dirNss "plantilla-$n"
        if (Test-Path $f) { $plantillas[$n] = [IO.File]::ReadAllLines($f) }
    }
    $listos = @{}
    if (-not $plantillas.Contains('client32u.ini') -or -not (Test-Path "$dirNss\CKSINI.exe")) { return $listos }
    $tmp = Join-Path $env:TEMP "nss_$($sala.NetSupport.RoomSpec)"
    $script:Temporales.Add($tmp)
    New-Item -ItemType Directory -Force $tmp | Out-Null
    Copy-Item "$dirNss\CKSINI.exe" "$tmp\CKSINI.exe" -Force
    $prueba = Ejecutar-CKSINI $tmp $plantillas ''
    if (-not $prueba) { Falla "CKSINI.exe no termino: no se pudo preparar la configuracion de NetSupport"; return $listos }
    foreach ($n in @($plantillas.Keys)) {
        if ($prueba[$n][0] -ne $plantillas[$n][0]) {
            $m = "CKSINI.exe no reproduce el checksum de plantilla-${n}: no son de la misma version de NetSupport"
            if ($n -eq 'client32u.ini') { Falla "$m. Hay que cambiarlos en el kit base."; return $listos }
            Aviso $m
            $plantillas.Remove($n)
        }
    }
    $res = Ejecutar-CKSINI $tmp $plantillas $sala.NetSupport.RoomSpec
    if (-not $res) { Falla "CKSINI.exe no termino: no se pudo preparar la configuracion de NetSupport"; return $listos }
    $dest = Join-Path $sala.Dir 'archivos\netsupport'
    foreach ($n in $res.Keys) {
        $listos[$n] = "$tmp\$n"
        try {
            New-Item -ItemType Directory -Force $dest -ErrorAction Stop | Out-Null
            Copy-Item "$tmp\$n" "$dest\$n" -Force -ErrorAction Stop
        } catch { Aviso "$n no se pudo guardar en el pendrive: el siguiente PC lo generara de nuevo" }
    }
    return $listos
}

function Configurar-SalaNetSupport($dir, $sala) {
    # client32u.ini (el que lee NetSupport 14) y client32.ini (compatibilidad), ambos con checksum propio.
    $roomSpec = $sala.NetSupport.RoomSpec
    $dirNss = Get-DirNetSupport
    $archivos = @(
        @{ Nombre = 'client32u.ini'; Listo = Join-Path $sala.Dir 'archivos\netsupport\client32u.ini'; Plantilla = Join-Path $dirNss 'plantilla-client32u.ini' },
        @{ Nombre = 'client32.ini';  Listo = Join-Path $sala.Dir 'archivos\netsupport\client32.ini';  Plantilla = Join-Path $dirNss 'plantilla-client32.ini' }
    )

    # 1) Origen: el de la sala (ya generado) > plantilla si ya es de esta sala > plantilla + CKSINI
    foreach ($a in $archivos) {
        if ((Test-Path $a.Listo) -and ((Get-Content $a.Listo) -match "^RoomSpec=$([regex]::Escape($roomSpec))$")) {
            $a.Origen = $a.Listo; $a.Desc = "archivo de la sala"
        } elseif ((Test-Path $a.Plantilla) -and ((Get-Content $a.Plantilla) -match "^RoomSpec=$([regex]::Escape($roomSpec))$")) {
            $a.Origen = $a.Plantilla; $a.Desc = "plantilla"
        }
    }
    if (-not $archivos[0].Origen) {
        $gen = Generar-IniNetSupport $sala
        foreach ($a in $archivos) { if (-not $a.Origen -and $gen[$a.Nombre]) { $a.Origen = $gen[$a.Nombre]; $a.Desc = 'generado en este PC con CKSINI' } }
    }

    if (-not $archivos[0].Origen) {
        Falla "No hay client32u.ini para $roomSpec (ni en la sala ni plantilla + CKSINI.exe). Vuelve a preparar el pendrive."
        Aviso "Sin client32u.ini el alumno queda en la sala por defecto 'Eval'."
        return
    }

    # 2) Detener al alumno para que no reescriba su configuracion
    $servicios = @(Get-CimInstance Win32_Service | Where-Object { $_.PathName -match 'client32\.exe' })
    foreach ($s in $servicios) { Stop-Service -Name $s.Name -Force -ErrorAction SilentlyContinue }
    Get-Process client32 -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2

    # 3) Copiar y comprobar
    foreach ($a in $archivos | Where-Object { $_.Origen }) {
        $d = Join-Path $dir $a.Nombre
        Copy-Item $a.Origen $d -Force
        if ((Get-Content $d) -match "^RoomSpec=$([regex]::Escape($roomSpec))$") { OK "$($a.Nombre): $roomSpec ($($a.Desc))" }
        else { Falla "$($a.Nombre): no quedo RoomSpec=$roomSpec" }
    }

    # 4) NO iniciar al alumno ahora (ver encabezado): queda en automatico y arranca en el reinicio final
    if (-not $servicios) { Falla "No se encontro el servicio del alumno (Client32)"; return }
    foreach ($s in $servicios) {
        if ($s.StartMode -ne 'Auto') { Set-Service -Name $s.Name -StartupType Automatic -ErrorAction SilentlyContinue }
        $modo = (Get-CimInstance Win32_Service -Filter "Name='$($s.Name)'").StartMode
        if ($modo -eq 'Auto') { OK "Servicio $($s.Name) detenido y en automatico: el alumno entra a $roomSpec al reiniciar" }
        else { Falla "El servicio $($s.Name) quedo en modo '$modo': el alumno no arrancara solo al reiniciar" }
    }
}

function Verificar-NetSupport($sala, [bool]$profesor) {
    $roomSpec = $sala.NetSupport.RoomSpec
    $dir = @("${env:ProgramFiles(x86)}\NetSupport\NetSupport School", "$env:ProgramFiles\NetSupport\NetSupport School") |
           Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $dir) { Falla "NetSupport School NO esta instalado"; return }
    if ($profesor) {
        OK "NetSupport instalado en $dir"
        Aviso "PC de profesor: revisa a mano que el Tutor abra y este asociado a $roomSpec"
        return
    }
    $ini = Join-Path $dir 'client32u.ini'
    if (-not (Test-Path $ini)) { Falla "Falta client32u.ini: el alumno queda en la sala 'Eval'" }
    elseif ((Get-Content $ini) -match "^RoomSpec=$([regex]::Escape($roomSpec))$") { OK "client32u.ini: $roomSpec" }
    else { Falla "client32u.ini tiene $(((Get-Content $ini) -match '^RoomSpec=') -join ' '), se esperaba RoomSpec=$roomSpec" }
    $svc = Get-CimInstance Win32_Service | Where-Object { $_.PathName -match 'client32\.exe' } | Select-Object -First 1
    if (-not $svc) { Falla "No existe el servicio del alumno (Client32)" }
    elseif ($svc.State -eq 'Running') { OK "Servicio Client32 en ejecucion" }
    else { Falla "Servicio Client32 $($svc.State) / $($svc.StartMode): reinicia el equipo; si sigue detenido, revisar el antivirus" }
}
