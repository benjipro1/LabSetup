# Instalador.ps1 - Windows Installer (MSI) y programas extra (programa.json: tipo, verificar, acciones).

function Test-MSIOcupado {
    # Windows Installer tiene tomado el mutex global mientras instala algo
    try { $m = $null; if ([Threading.Mutex]::TryOpenExisting('Global\_MSIExecute', [ref]$m)) { $m.Dispose(); return $true } }
    catch [UnauthorizedAccessException] { return $true } catch {}
    return $false
}

function Esperar-InstaladorMSI([int]$minutos = 5) {
    # Si Windows Update u otro programa esta instalando, un MSI nuevo falla con 1618.
    for ($i = 0; $i -lt ($minutos * 12); $i++) {
        if (-not (Test-MSIOcupado)) { return }
        if ($i -eq 0) { Aviso "Hay otra instalacion en curso (Windows Update?). Esperando hasta $minutos minutos..." }
        Start-Sleep -Seconds 5
    }
    Aviso "La otra instalacion sigue en curso; se intenta igual."
}

function Get-ResultadoMSI([datetime]$desde, [string]$msiLog, [string]$producto) {
    # Que dijo Windows Installer sobre $producto desde $desde: estado final (0 = OK) y lineas utiles.
    $r = [pscustomobject]@{ Estado = $null; Lineas = @() }
    $ev = Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'MsiInstaller'; StartTime = $desde.AddSeconds(-5) } -ErrorAction SilentlyContinue |
          Where-Object { -not $producto -or $_.Message -match [regex]::Escape($producto) } | Sort-Object TimeCreated
    foreach ($e in $ev) {
        if ($e.Id -in 1033, 1034, 11707, 11708, 11724) { $r.Lineas += "MSI evento $($e.Id): $(($e.Message -split "`r?`n")[0])" }
        # Evento 1033 en espanol: "Resultado de la instalacion: 0"; en ingles: "...success or error status: 0"
        if ($e.Message -match '(?:resultado de la instalaci.{1,2}n|estado|status)[^:]*:\s*(\d+)') { $r.Estado = [int]$Matches[1] }
        elseif ($e.Id -eq 11707) { $r.Estado = 0 } elseif ($e.Id -eq 11708 -and $null -eq $r.Estado) { $r.Estado = 1603 }
    }
    if ($msiLog -and (Test-Path $msiLog)) {
        $txt = Get-Content $msiLog -ErrorAction SilentlyContinue
        if ($null -eq $r.Estado) {
            $patron = '(?:Installation success or error status|estado de error o .{1,2}xito de la instalaci.{1,2}n|resultado de la instalaci.{1,2}n):\s*(\d+)'
            $fin = $txt | Where-Object { $_ -match $patron } | Select-Object -Last 1
            if ($fin -and $fin -match $patron) { $r.Estado = [int]$Matches[1] }
        }
        # Contexto del primer fallo ("Return value 3"): las lineas anteriores suelen decir que accion fallo
        $i = [array]::FindIndex([string[]]$txt, [Predicate[string]]{ param($x) $x -match 'Return value 3|Valor devuelto 3' })
        if ($i -ge 0) { $r.Lineas += ($txt[[Math]::Max(0, $i - 6)..$i] | ForEach-Object { "MSI log: $($_.Trim())" }) }
    }
    return $r
}

function Esperar-Proceso($proceso, [int]$minutos) {
    # $true si termino a tiempo. No se mata el proceso: puede ser un instalador que sigue trabajando.
    if ($proceso.WaitForExit($minutos * 60000)) { return $true }
    return $false
}

function Get-ProgramasInstalados {
    Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
                     'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
        Where-Object { $_.DisplayName }
}

function Test-ProgramaVerificado($prog) {
    # $true / $false segun la regla "verificar"; $null si el programa no tiene regla
    switch ($prog.VerTipo) {
        'archivo'     { return (Test-Path ([Environment]::ExpandEnvironmentVariables($prog.VerValor))) }
        'desinstalar' { return [bool](Get-ProgramasInstalados | Where-Object { $_.DisplayName -like "*$($prog.VerValor)*" }) }
        default       { return $null }
    }
}

function Nuevo-Contexto($sala, [string]$numero, [bool]$profesor) {
    # Valores de los comodines (ver docs/formato-datos.md)
    [ordered]@{
        SALA        = $sala.Id
        SALA_NOMBRE = $sala.Nombre
        EQUIPO      = $numero
        NOMBRE      = $env:COMPUTERNAME
        PREFIJO     = $sala.Prefijo
        TIPO_EQUIPO = $(if ($profesor) { 'profesor' } else { 'alumno' })
        TECNICO     = $script:Cfg.Tecnico
        DOMINIO     = $(if ($sala.Dominio.Unir) { $sala.Dominio.Fqdn } else { '' })
        SALA_DIR    = $sala.Dir
        PROGRAMA    = ''
    }
}

function Instalar-Programa($prog, $sala, $ctx, [bool]$profesor) {
    $c = [ordered]@{}; foreach ($k in $ctx.Keys) { $c[$k] = $ctx[$k] }; $c.PROGRAMA = $prog.Dir; $ctx = $c
    Paso "Programa $($prog.Nombre)"
    if ($prog.Tipo -ne 'copiar' -and -not (Test-Path $prog.Instalador)) { Falla "No esta el instalador $($prog.Instalador)"; return }

    $ya = Test-ProgramaVerificado $prog
    if ($ya -eq $true) {
        OK "Ya estaba instalado"
    } else {
        $argumentos = Expandir $prog.Argumentos $ctx
        $inicio = Get-Date
        $codigo = $null
        switch ($prog.Tipo) {
            'msi' {
                $msiLog = Join-Path "$env:WINDIR\Temp" "labsetup_$($prog.Id)_$(Get-Date -Format HHmmss).log"
                $script:Temporales.Add($msiLog)
                $linea = "/i `"$($prog.Instalador)`" /qn /norestart $argumentos /L*v `"$msiLog`""
                for ($intento = 1; $intento -le 2; $intento++) {
                    Esperar-InstaladorMSI
                    Write-Host "  Instalando (MSI, en silencio)..."
                    $p = Start-Process msiexec.exe -ArgumentList $linea -PassThru
                    if (-not (Esperar-Proceso $p $prog.TiempoMaxMin)) { Falla "El instalador no termino en $($prog.TiempoMaxMin) min"; return }
                    $codigo = $p.ExitCode
                    if ($codigo -ne 1618) { break }
                    Aviso "Codigo 1618: otra instalacion estaba en curso. Se espera y se reintenta."
                }
                if ($codigo -notin $prog.CodigosOk) {
                    $res = Get-ResultadoMSI $inicio $msiLog ''
                    $res.Lineas | Select-Object -Last 8 | ForEach-Object { Info $_ }
                }
            }
            'exe-silencioso' {
                Write-Host "  Instalando en silencio: $(Split-Path $prog.Instalador -Leaf) $argumentos"
                $p = Start-Process $prog.Instalador -ArgumentList $argumentos -PassThru
                if (-not (Esperar-Proceso $p $prog.TiempoMaxMin)) { Falla "El instalador no termino en $($prog.TiempoMaxMin) min"; return }
                $codigo = $p.ExitCode
                # Muchos setup.exe vuelven antes que el MSI que lanzan: esperar mientras Windows Installer trabaje
                for ($i = 0; (Test-MSIOcupado) -and $i -lt ($prog.TiempoMaxMin * 20); $i++) {
                    if ($i % 10 -eq 0) { Write-Host "  esperando a que termine Windows Installer... ($($i*3)s)" }
                    Start-Sleep -Seconds 3
                }
            }
            'asistente' {
                Write-Host "  Se abre el instalador: completalo en pantalla. El motor espera a que se cierre." -ForegroundColor White
                $p = if ($argumentos) { Start-Process $prog.Instalador -ArgumentList $argumentos -PassThru } else { Start-Process $prog.Instalador -PassThru }
                $p.WaitForExit()
                $codigo = $p.ExitCode
            }
            'comando' {
                Write-Host "  Ejecutando: $(Split-Path $prog.Instalador -Leaf) $argumentos"
                $p = if ($argumentos) { Start-Process $prog.Instalador -ArgumentList $argumentos -PassThru -WindowStyle Hidden } else { Start-Process $prog.Instalador -PassThru -WindowStyle Hidden }
                if (-not (Esperar-Proceso $p $prog.TiempoMaxMin)) { Falla "El comando no termino en $($prog.TiempoMaxMin) min"; return }
                $codigo = $p.ExitCode
            }
            'copiar' {
                $dest = Expandir $prog.Destino $ctx
                try {
                    New-Item -ItemType Directory -Force $dest | Out-Null
                    if (Test-Path $prog.Instalador -PathType Container) { Copy-Item "$($prog.Instalador)\*" $dest -Recurse -Force -ErrorAction Stop }
                    else { Copy-Item $prog.Instalador $dest -Force -ErrorAction Stop }
                    $codigo = 0
                    if ($prog.AccesoDirecto -and $prog.AccesoDirecto.ejecutable) {
                        $lnk = Join-Path "$env:PUBLIC\Desktop" "$(Valor $prog.AccesoDirecto.nombre $prog.Nombre).lnk"
                        $sh = New-Object -ComObject WScript.Shell
                        $acc = $sh.CreateShortcut($lnk)
                        $acc.TargetPath = Join-Path $dest $prog.AccesoDirecto.ejecutable
                        $acc.WorkingDirectory = $dest
                        $acc.Save()
                        OK "Acceso directo en el Escritorio publico: $(Split-Path $lnk -Leaf)"
                    }
                } catch { Falla "No se pudo copiar a ${dest}: $($_.Exception.Message)"; return }
            }
        }
        if ($prog.Tipo -ne 'asistente' -and $codigo -notin $prog.CodigosOk) {
            Falla "Termino con codigo $codigo (validos: $($prog.CodigosOk -join ', '))"
            return
        }
        $ver = Test-ProgramaVerificado $prog
        if ($ver -eq $false) { Falla "Despues de instalar no se encuentra: $($prog.VerTipo) '$($prog.VerValor)'"; return }
        OK "Instalado (codigo $codigo)$(if ($ver -eq $true) { ' y verificado' })"
    }

    foreach ($a in $prog.Acciones) {
        if (-not (Test-Aplica ([string](Valor $a.aplicaA 'todos')).ToLower() $profesor)) { continue }
        try { Ejecutar-Accion $a $prog $sala $ctx }
        catch { Falla "Accion '$($a.tipo)': $($_.Exception.Message)" }
    }
}

function Ejecutar-Accion($a, $prog, $sala, $ctx) {
    $tipo = ([string]$a.tipo).ToLower()
    switch ($tipo) {
        'copiar-por-sala' {
            $origen = Join-Path $sala.Dir "archivos\$($prog.Id)\$(([string]$a.archivo) -replace '/', '\')"
            if (-not (Test-Path $origen)) { throw "la sala $($sala.Id) no tiene archivos\$($prog.Id)\$($a.archivo)" }
            $dest = Expandir $a.destino $ctx
            New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
            Copy-Item $origen $dest -Force -ErrorAction Stop
            OK "Copiado $($a.archivo) de la sala -> $dest"
        }
        'plantilla' {
            $origen = Join-Path $prog.Dir (([string]$a.origen) -replace '/', '\')
            if (-not (Test-Path $origen)) { throw "no existe la plantilla $origen" }
            # Se conserva la codificacion del archivo original (con o sin BOM)
            $lector = New-Object IO.StreamReader($origen, (New-Object Text.UTF8Encoding $false), $true)
            try { $texto = $lector.ReadToEnd(); $cod = $lector.CurrentEncoding } finally { $lector.Close() }
            $conBom = ((([IO.File]::ReadAllBytes($origen) | Select-Object -First 2) -join ',') -in @('239,187', '255,254', '254,255'))
            if (-not $conBom) { $cod = New-Object Text.UTF8Encoding $false }
            $dest = Expandir $a.destino $ctx
            New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
            [IO.File]::WriteAllText($dest, (Expandir $texto $ctx), $cod)
            OK "Plantilla $($a.origen) -> $dest"
        }
        'copiar' {
            $origen = Join-Path $prog.Dir (([string]$a.origen) -replace '/', '\')
            if (-not (Test-Path $origen)) { throw "no existe $origen" }
            $dest = Expandir $a.destino $ctx
            if (Test-Path $origen -PathType Container) {
                New-Item -ItemType Directory -Force $dest | Out-Null
                Copy-Item "$origen\*" $dest -Recurse -Force -ErrorAction Stop
            } else {
                New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
                Copy-Item $origen $dest -Force -ErrorAction Stop
            }
            OK "Copiado $($a.origen) -> $dest"
        }
        'registro' {
            $ruta = [string]$a.ruta
            $tipoValor = [string](Valor $a.tipoValor 'String')
            if ($tipoValor -notin 'String', 'DWord', 'QWord', 'ExpandString', 'MultiString') { throw "tipoValor '$tipoValor' no soportado" }
            if (-not (Test-Path $ruta)) { New-Item -Path $ruta -Force | Out-Null }
            $v = Expandir ([string]$a.valor) $ctx
            New-ItemProperty -Path $ruta -Name $a.nombre -Value $v -PropertyType $tipoValor -Force -ErrorAction Stop | Out-Null
            OK "Registro $ruta\$($a.nombre) = $v"
        }
        'comando' {
            $exe = Expandir $a.ejecutable $ctx
            $arg = Expandir ([string](Valor $a.argumentos '')) $ctx
            $ok = @(if ($a.codigosOk) { $a.codigosOk | ForEach-Object { [int]$_ } } else { 0 })
            $p = if ($arg) { Start-Process $exe -ArgumentList $arg -PassThru -WindowStyle Hidden } else { Start-Process $exe -PassThru -WindowStyle Hidden }
            if (-not (Esperar-Proceso $p $prog.TiempoMaxMin)) { throw "no termino en $($prog.TiempoMaxMin) min" }
            if ($p.ExitCode -notin $ok) { throw "$(Split-Path $exe -Leaf) devolvio $($p.ExitCode)" }
            OK "Comando $(Split-Path $exe -Leaf) (codigo $($p.ExitCode))"
        }
        'servicio' {
            $nombre = [string]$a.nombre
            if (-not (Get-Service $nombre -ErrorAction SilentlyContinue)) { throw "no existe el servicio $nombre" }
            switch (([string]$a.accion).ToLower()) {
                'detener'    { Stop-Service $nombre -Force -ErrorAction Stop }
                'iniciar'    { Start-Service $nombre -ErrorAction Stop }
                'automatico' { Set-Service $nombre -StartupType Automatic -ErrorAction Stop }
                'manual'     { Set-Service $nombre -StartupType Manual -ErrorAction Stop }
                default      { throw "accion de servicio '$($a.accion)' desconocida" }
            }
            OK "Servicio ${nombre}: $($a.accion)"
        }
        default { throw "tipo de accion '$tipo' desconocido" }
    }
}
