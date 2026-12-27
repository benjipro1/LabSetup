# Registro.ps1 - registro (transcript), marca de "en curso" para detectar cortes, resumen.csv y reportes
# para el dashboard (formato labsetup.reporte/1, ver docs/formato-datos.md).
#
#   logs\_en_curso\              registro y marca EN_CURSO_<serie> mientras corre
#   logs\Sala<id>\instalacion|errores|verificacion|diagnostico\
#   logs\SinSala\...             si se salio antes de saber la sala
#   logs\reportes\<runId>_r<n>.json   pendientes de enviar; enviados\ y rechazados\ una vez procesados
#   logs\resumen.csv             una fila por ejecucion (";" para Excel)

function Iniciar-Registro {
    $script:DirLogs     = $script:Cfg.DirLogs
    $script:DirCurso    = Join-Path $script:DirLogs '_en_curso'
    $script:DirReportes = Join-Path $script:DirLogs 'reportes'
    New-Item -ItemType Directory -Force $script:DirCurso, $script:DirReportes -ErrorAction SilentlyContinue | Out-Null
    $script:Inicio         = Get-Date
    $script:RunId          = [guid]::NewGuid().ToString()
    $script:Revision       = 0
    $script:EquipoAnterior = $env:COMPUTERNAME
    $script:NombreNuevo    = $null     # nombre que tendra el equipo tras la fase 1
    $script:SalaActual     = $null
    $script:FaseLog        = $null
    $script:TipoEquipo     = ''
    $script:LogFinal       = $null
    $script:Serie          = Get-Serie
    $script:Marca          = Join-Path $script:DirCurso "EN_CURSO_$($script:Serie).txt"
    $script:LogActual      = Join-Path $script:DirCurso "$($env:COMPUTERNAME)_$(Get-Date -Format yyyyMMdd_HHmmss).log"
    try { Start-Transcript -Path $script:LogActual | Out-Null }
    catch { Write-Host "[!] No se pudo crear el registro en logs\ (pendrive protegido o lleno?)" -ForegroundColor Yellow }
}

function Cancelar-Registro {
    # Se salio del menu sin elegir una fase: no queda registro ni reporte
    try { Stop-Transcript | Out-Null } catch {}
    Quitar-Marca
    if ($script:LogActual) { Remove-Item $script:LogActual -Force -ErrorAction SilentlyContinue }
    $script:LogActual = $null
}

function Fijar-Sala($sala) { $script:SalaActual = $sala; Guardar-Marca }

function Reintentar([scriptblock]$accion) {
    # Archivos del pendrive ocupados un instante (el antivirus revisa lo recien escrito): insiste hasta 5 s
    for ($i = 1; $i -le 10; $i++) {
        try { return (& $accion) } catch { if ($i -eq 10) { throw }; Start-Sleep -Milliseconds 500 }
    }
}

function Get-CarpetaSala([string]$salaId, [string]$equipo) {
    if (-not $salaId -and $equipo) { $e = Get-SalaDeEquipo $equipo; if ($e) { $salaId = $e.Sala.Id } }
    if ($salaId) { "Sala$salaId" } else { 'SinSala' }
}

# ------------------------------------------------------------------ quien configura
function Elegir-Operador {
    # Deja en Cfg.Tecnico a quien esta configurando este equipo: es el nombre que va en el registro y en el dashboard.
    # No propone a nadie (lo pidio el usuario): Enter solo no elige, hay que marcar un nombre.
    $nombres = @($script:Cfg.Operadores)
    # Un nombre escrito a mano queda en la lista por 12 horas (la misma jornada), para no repetirlo en cada equipo
    $nota = Join-Path $script:DirCurso 'otra_persona.txt'
    $otros = @()
    try {
        if ((Test-Path $nota) -and [Math]::Abs(((Get-Date) - (Get-Item $nota).LastWriteTime).TotalHours) -lt 12) {
            $otros = @([IO.File]::ReadAllLines($nota) | Where-Object { $_.Trim() -and $nombres -notcontains $_.Trim() } | ForEach-Object { $_.Trim() })
        }
    } catch {}
    $nombres = @($nombres + $otros)
    Write-Host "`nQuien esta configurando este equipo?" -ForegroundColor Cyan
    for ($i = 0; $i -lt $nombres.Count; $i++) { Write-Host ("  [{0}] {1}" -f ($i + 1), $nombres[$i]) }
    Write-Host "  [0] Otra persona"
    $quien = ''
    while (-not $quien) {
        $r = ([string](Read-Host 'Escribe tu numero')).Trim()
        if ($r -eq '0') {
            $o = (([string](Read-Host 'Nombre y apellido')) -replace '[\x00-\x1F]', ' ').Trim()
            if ($o.Length -ge 3 -and $o.Length -le 60 -and $o -notmatch '^\d+$') {
                $quien = $o
                if ($nombres -notcontains $o) { try { Escribir-Utf8 $nota ((@($otros) + $o) -join "`r`n") } catch {} }
            } else { Write-Host '  [!] Escribe el nombre y el apellido' -ForegroundColor Yellow }
        }
        elseif ($r -match '^\d{1,3}$' -and [int]$r -le $nombres.Count) { $quien = $nombres[[int]$r - 1] }
        else {
            # Tambien vale escribir parte del nombre, si calza con uno solo
            $c = @(if ($r -and $r -notmatch '^\d+$') { $nombres | Where-Object { $_.IndexOf($r, [StringComparison]::CurrentCultureIgnoreCase) -ge 0 } })
            if ($c.Count -eq 1) { $quien = $c[0] } else { Write-Host '  [!] Elige un numero de la lista' -ForegroundColor Yellow }
        }
    }
    $script:Cfg.Tecnico = $quien
    Write-Host "  Configura: $quien" -ForegroundColor Green
    Guardar-Marca
}

# ------------------------------------------------------------------ marca EN_CURSO
function Guardar-Marca {
    if (-not $script:Marca) { return }
    try {
        @("Equipo : $env:COMPUTERNAME",
          "Sala   : $(if ($script:SalaActual) { $script:SalaActual.Id } else { '(sin elegir)' })",
          "Fase   : $script:FaseLog",
          "Paso   : $script:PasoActual",
          "Hora   : $(Get-Date -Format 'dd-MM-yyyy HH:mm:ss')",
          "Inicio : $($script:Inicio.ToString('yyyy-MM-ddTHH:mm:sszzz'))",
          "Tipo   : $script:TipoEquipo",
          "Quien  : $($script:Cfg.Tecnico)",
          "Nuevo  : $script:NombreNuevo",
          "RunId  : $script:RunId",
          "Log    : $script:LogActual") | Set-Content $script:Marca -Encoding UTF8 -ErrorAction Stop
    } catch {}
}
function Quitar-Marca { if ($script:Marca) { Remove-Item $script:Marca -Force -ErrorAction SilentlyContinue } }

function Revisar-Corte {
    # Si la ejecucion anterior en este PC no alcanzo a terminar (ventana cerrada, pendrive retirado, corte de
    # luz o el antivirus cerro el proceso), lo explica, archiva su registro como _CORTADO y genera su reporte.
    if (-not (Test-Path $script:Marca)) { return }
    $m = @{}
    Get-Content $script:Marca -Encoding UTF8 -ErrorAction SilentlyContinue | ForEach-Object {
        if ($_ -match '^(\w+)\s*:\s?(.*)$') { $m[$Matches[1]] = $Matches[2].Trim() }
    }
    Write-Host ""
    Write-Host "  ================================================================" -ForegroundColor Yellow
    Write-Host "   LA EJECUCION ANTERIOR EN ESTE PC SE CORTO SIN TERMINAR" -ForegroundColor Yellow
    Write-Host "  ================================================================" -ForegroundColor Yellow
    foreach ($k in 'Equipo', 'Sala', 'Fase', 'Paso', 'Hora') { Write-Host ("   {0,-7}: {1}" -f $k, $m[$k]) -ForegroundColor Yellow }
    Write-Host ""
    Write-Host "   El motor no alcanzo a mostrar ningun error: algo lo cerro desde afuera." -ForegroundColor Yellow
    Write-Host "   Causas posibles: se cerro la ventana, se retiro el pendrive, el equipo se reinicio o" -ForegroundColor Yellow
    Write-Host "   se apago, o el ANTIVIRUS corto el proceso (si pasa siempre en el mismo paso, es lo" -ForegroundColor Yellow
    Write-Host "   mas probable: ejecuta DIAGNOSTICO.bat y revisa la consola del antivirus)." -ForegroundColor Yellow

    $salaId = if ($m['Sala'] -match '^[A-Za-z0-9-]+$') { $m['Sala'] } else { '' }
    $fase   = if ($m['Fase'] -match '^F\d$') { $m['Fase'] } else { '' }
    $log    = $m['Log']
    if ($log -and $m['RunId']) {
        $dest = Join-Path $script:DirLogs "$(Get-CarpetaSala $salaId $m['Equipo'])\errores"
        New-Item -ItemType Directory -Force $dest | Out-Null
        $nuevo = Join-Path $dest "$([IO.Path]::GetFileNameWithoutExtension($log))$(if ($fase) { "_$fase" })_CORTADO.log"
        try { Reintentar { Move-Item $log $nuevo -Force -ErrorAction Stop } }
        catch {
            # El corte se reporta igual, con lo que dice la marca en lugar del registro
            $lineas = @('El registro original no se pudo leer (ocupado, danado o borrado):', "  $log", "  $($_.Exception.Message)", '') +
                      @(Get-Content $script:Marca -Encoding UTF8 -ErrorAction SilentlyContinue)
            Set-Content $nuevo -Value $lineas -Encoding UTF8 -ErrorAction SilentlyContinue
        }
        if (Test-Path $nuevo) {
            Write-Host "   Registro cortado guardado en: $nuevo" -ForegroundColor Yellow
            $quien = if ($m['Quien']) { $m['Quien'] } else { $script:Cfg.Tecnico }
            Agregar-Resumen $m['Equipo'] (Get-CarpetaSala $salaId $m['Equipo']) $fase 'errores_CORTADO' '' '' $m['RunId'] $nuevo $quien
            $sala = if ($salaId) { Get-Sala $salaId } else { $null }
            $rep = Nuevo-Reporte -RunId $m['RunId'] -Revision 1 -Inicio $m['Inicio'] `
                -Equipo $(if ($m['Nuevo']) { $m['Nuevo'] } else { $m['Equipo'] }) -EquipoAnterior $m['Equipo'] `
                -Sala $sala -Fase $fase -TipoEquipo $m['Tipo'] -Tecnico $quien -Resultado 'cortado' -Errores 1 -Avisos 0 `
                -Modulos ([ordered]@{}) -Programas ([ordered]@{}) `
                -Pasos @([ordered]@{ paso = $m['Paso']; estado = 'error'; mensajes = @("El proceso se corto en este paso ($($m['Hora'])): lo cerraron desde afuera") })
            Escribir-Reporte $rep $nuevo | Out-Null
        }
    }
    Write-Host ""
    Quitar-Marca
    Read-Host "   Enter para continuar"
}

# ------------------------------------------------------------------ archivar registro
function Archivar-Log([bool]$conError, [string]$sufijo = '') {
    # Cierra el registro, lo mueve a logs\Sala<id>\instalacion|errores|verificacion\ y genera el reporte.
    # Solo una vez por ejecucion.
    if ($script:LogFinal -or -not $script:LogActual) { return }
    try { Stop-Transcript | Out-Null } catch {}
    if (-not (Test-Path $script:LogActual)) { return }
    $tipo    = if ($conError) { 'errores' } elseif ($script:FaseLog -eq 'F3') { 'verificacion' } else { 'instalacion' }
    $salaId  = if ($script:SalaActual) { $script:SalaActual.Id } else { '' }
    $carpeta = Get-CarpetaSala $salaId $env:COMPUTERNAME
    $destDir = Join-Path $script:DirLogs "$carpeta\$tipo"
    $base    = [IO.Path]::GetFileNameWithoutExtension($script:LogActual)
    $fase    = if ($script:FaseLog) { "_$($script:FaseLog)" } else { '' }
    try {
        New-Item -ItemType Directory -Force $destDir | Out-Null
        $script:LogFinal = Join-Path $destDir "$base$fase$sufijo.log"
        Reintentar { Move-Item $script:LogActual $script:LogFinal -Force -ErrorAction Stop }
    } catch { $script:LogFinal = $script:LogActual }
    Agregar-Resumen $(Get-EquipoReporte) $carpeta $script:FaseLog "$tipo$sufijo" $script:Errores $script:Avisos $script:RunId $script:LogFinal
    Guardar-Reporte
}

function Anotar-Log([string[]]$lineas, [bool]$aErrores) {
    # Agrega lineas al registro ya archivado (ej. resultado de Deep Freeze), lo pasa a errores\ si corresponde
    # (o lo devuelve a instalacion\ si al reintentar no quedo ningun error) y genera una nueva
    # revision del reporte con el estado actualizado.
    if (-not $script:LogFinal -or -not (Test-Path $script:LogFinal)) { return }
    Add-Content $script:LogFinal -Value $lineas -ErrorAction SilentlyContinue
    $nuevo = if ($aErrores) { $script:LogFinal -replace '\\instalacion\\', '\errores\' }
             elseif (-not $script:Errores) { $script:LogFinal -replace '\\errores\\', '\instalacion\' }
    if ($nuevo -and $nuevo -ne $script:LogFinal) {
        New-Item -ItemType Directory -Force (Split-Path $nuevo) | Out-Null
        Move-Item $script:LogFinal $nuevo -Force -ErrorAction SilentlyContinue
        if (Test-Path $nuevo) { $script:LogFinal = $nuevo }
    }
    Guardar-Reporte
}

function Agregar-Resumen($equipo, $carpetaSala, $fase, $resultado, $errores, $avisos, $runId, $log, $quien = $script:Cfg.Tecnico) {
    try {
        $csv = Join-Path $script:DirLogs 'resumen.csv'
        if (-not (Test-Path $csv)) { 'Fecha;Equipo;Sala;Fase;Resultado;Errores;Avisos;Tecnico;RunId;Registro' | Set-Content $csv -Encoding UTF8 }
        $rel = if ($log) { $log.Replace("$($script:DirLogs)\", '') } else { '' }
        "$(Get-Date -Format 'dd-MM-yyyy HH:mm');$equipo;$($carpetaSala -replace '^Sala', '');$fase;$resultado;$errores;$avisos;$quien;$runId;$rel" |
            Add-Content $csv -Encoding UTF8
    } catch {}
}

# ------------------------------------------------------------------ reportes
function Get-EquipoReporte { if ($script:NombreNuevo) { $script:NombreNuevo } else { $env:COMPUTERNAME } }

function Nuevo-Reporte {
    param($RunId, [int]$Revision, $Inicio, $Equipo, $EquipoAnterior, $Sala, $Fase, $TipoEquipo, $Resultado,
          [int]$Errores, [int]$Avisos, $Modulos, $Programas, $Pasos, $Tecnico = $script:Cfg.Tecnico)
    # En este PS 5.1, @($lista) con una List[object] falla con "Los tipos de argumentos no coinciden":
    # se usa [object[]]. Y el [ordered] de la sala se arma aparte (dentro del literal tambien fallaba).
    $listaPasos = [object[]]$Pasos
    $infoSala = $null
    if ($Sala) {
        $infoSala = [ordered]@{}
        $infoSala.id = $Sala.Id; $infoSala.nombre = $Sala.Nombre; $infoSala.prefijo = $Sala.Prefijo
        $infoSala.cantidadEquipos = $Sala.Cantidad; $infoSala.configuradaPor = $Sala.ConfiguradaPor
    }
    [ordered]@{
        esquema         = 'labsetup.reporte/1'
        runId           = [string]$RunId
        revision        = $Revision
        versionLabSetup = $script:Version
        inicio          = [string]$Inicio
        fin             = (Get-Date).ToString('yyyy-MM-ddTHH:mm:sszzz')
        equipo          = [string]$Equipo
        equipoAnterior  = [string]$EquipoAnterior
        serie           = $script:Serie
        sala            = $infoSala
        tecnico         = [string]$Tecnico
        pendriveDe      = $script:Cfg.Dueno
        fase            = [string]$Fase
        tipoEquipo      = [string]$TipoEquipo
        resultado       = $Resultado
        errores         = $Errores
        avisos          = $Avisos
        modulos         = $Modulos
        programas       = $Programas
        pasos           = $listaPasos
    }
}

function Guardar-Reporte {
    # Reporte de la ejecucion actual (cada llamada es una revision nueva: 1, 2...)
    if (-not $script:FaseLog -or -not $script:LogFinal -or -not (Test-Path $script:LogFinal)) { return }
    $script:Revision++
    $res = if ($script:Errores -gt 0) { 'errores' } else { 'ok' }
    $rep = Nuevo-Reporte -RunId $script:RunId -Revision $script:Revision -Inicio $script:Inicio.ToString('yyyy-MM-ddTHH:mm:sszzz') `
        -Equipo (Get-EquipoReporte) -EquipoAnterior $script:EquipoAnterior -Sala $script:SalaActual -Fase $script:FaseLog `
        -TipoEquipo $script:TipoEquipo -Resultado $res -Errores $script:Errores -Avisos $script:Avisos `
        -Modulos $script:EstadoModulos -Programas $script:EstadoProgramas -Pasos $script:Pasos
    Escribir-Reporte $rep $script:LogFinal | Out-Null
}

function Escribir-Reporte($rep, [string]$rutaLog) {
    try {
        $f = Get-Item $rutaLog -ErrorAction Stop
        $rep.log = [ordered]@{ archivo = $f.Name; bytes = $f.Length; sha256 = (Reintentar { Get-FileHash $f.FullName -Algorithm SHA256 -ErrorAction Stop }).Hash.ToLower() }
        $ruta = Join-Path $script:DirReportes "$($rep.runId)_r$($rep.revision).json"
        Escribir-Utf8 $ruta ($rep | ConvertTo-Json -Depth 8)
    } catch {
        Write-Host "  [!] No se pudo guardar el reporte: $($_.Exception.Message)" -ForegroundColor Yellow
        return 'error'
    }
    $r = Enviar-Reporte $ruta $f.FullName
    if ($r -eq 'enviado') { Enviar-Pendientes }
    return $r
}

function Enviar-Reporte([string]$rutaRep, [string]$rutaLog) {
    # POST {url}/api/v1/reportes con {"reporte": {...}, "log": "<base64>"}. Sin url: queda en el pendrive.
    # Solo cuenta como enviado si contesta EL DASHBOARD: el inicio de sesion de Cloudflare Access y los filtros web
    # tambien responden 200, y dar por enviado ese reporte lo perderia.
    $d = $script:Cfg.Dashboard
    if (-not $d.Url) { return 'sin-dashboard' }
    try {
        $bytes = [IO.File]::ReadAllBytes($rutaLog)
        $log = [Convert]::ToBase64String($bytes)
        # El registro sigue creciendo despues de la revision 1 (resultado de Deep Freeze): una revision que quedo
        # pendiente ya no calza con el y seria rechazada. Se envia sin registro; la ultima revision si lo lleva.
        if ((Get-Sha256 $bytes) -ne (Leer-Json $rutaRep).log.sha256) { $log = '' }
        $cuerpo = [Text.Encoding]::UTF8.GetBytes('{"reporte":' + [IO.File]::ReadAllText($rutaRep) + ',"log":"' + $log + '"}')
        $r = Invoke-HttpDashboard "$($d.Url)/api/v1/reportes" 'POST' $cuerpo 15
    } catch { $r = [pscustomobject]@{ Codigo = 0; Cuerpo = ''; Ubicacion = ''; Error = $_.Exception.Message } }
    $c = $r.Codigo
    if ($c -in 200, 201 -and $r.Cuerpo -match '"resultado"\s*:') {
        Mover-Reporte $rutaRep 'enviados'
        Write-Host "  Reporte enviado al dashboard." -ForegroundColor DarkGray
        return 'enviado'
    }
    if ($c -eq 413 -or ($c -in 409, 422 -and $r.Cuerpo -match '"error"\s*:')) {
        Mover-Reporte $rutaRep 'rechazados'
        try { Escribir-Utf8 ((Join-Path (Join-Path $script:DirReportes 'rechazados') ([IO.Path]::GetFileNameWithoutExtension($rutaRep))) + '.motivo.txt') "HTTP $c`r`n$($r.Cuerpo)" } catch {}
        Write-Host "  [!] El dashboard rechazo el reporte (HTTP $c). Motivo en logs\reportes\rechazados\." -ForegroundColor Yellow
        return 'rechazado'
    }
    $que = if ($c -eq 0) { $r.Error }
           elseif ($r.Ubicacion -match 'cloudflareaccess\.com') { 'Cloudflare Access pide iniciar sesion: revisa el token de servicio en config\secretos.json' }
           elseif ($c -ge 300 -and $c -lt 400) { 'la direccion lleva a otra pagina: revisa la direccion del dashboard' }
           elseif ($c -in 401, 403) { "acceso denegado (HTTP $c): revisa el token del dashboard y el de Cloudflare Access en config\secretos.json" }
           elseif ($c -in 200, 201) { 'respondio otra pagina, no el dashboard: filtro web o portal de la red' }
           else { "HTTP $c" }
    Write-Host "  [!] No se pudo enviar el reporte al dashboard ($que). Queda en el pendrive para subirlo despues." -ForegroundColor Yellow
    return 'pendiente'
}

function Get-Sha256([byte[]]$bytes) {
    $h = [Security.Cryptography.SHA256]::Create()
    try { ([BitConverter]::ToString($h.ComputeHash($bytes)) -replace '-', '').ToLower() } finally { $h.Dispose() }
}

function Mover-Reporte([string]$ruta, [string]$sub) {
    $dir = Join-Path $script:DirReportes $sub
    New-Item -ItemType Directory -Force $dir | Out-Null
    Move-Item $ruta (Join-Path $dir (Split-Path $ruta -Leaf)) -Force -ErrorAction SilentlyContinue
}

function Enviar-Pendientes {
    # Reintenta (hasta 20) reportes que quedaron en el pendrive; se detiene en el primer fallo de red
    $pend = @(Get-ChildItem $script:DirReportes -Filter '*.json' -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -First 20)
    foreach ($p in $pend) {
        try { $nombreLog = (Leer-Json $p.FullName).log.archivo } catch { continue }
        $log = Get-ChildItem $script:DirLogs -Recurse -Filter $nombreLog -File -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $log) { continue }
        if ((Enviar-Reporte $p.FullName $log.FullName) -eq 'pendiente') { return }
    }
}

# ------------------------------------------------------------------ peticiones y prueba de conexion con el dashboard
function Invoke-HttpDashboard([string]$url, [string]$metodo = 'GET', [byte[]]$cuerpo = $null, [int]$segundos = 10) {
    # Peticion sin seguir redirecciones (Cloudflare Access redirige a su pagina de inicio de sesion si falta el
    # token de servicio). Devuelve Codigo (0 = sin respuesta), Cuerpo, Ubicacion y Error.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $d = $script:Cfg.Dashboard
    $resp = $null
    try {
        $req = [Net.HttpWebRequest]::Create($url)
        $req.Method = $metodo; $req.Timeout = $segundos * 1000; $req.ReadWriteTimeout = $segundos * 1000; $req.AllowAutoRedirect = $false; $req.UserAgent = "LabSetup/$script:Version"
        if ($d.Token) { $req.Headers.Add('Authorization', "Bearer $($d.Token)") }
        if ($d.CfId)  { $req.Headers.Add('CF-Access-Client-Id', $d.CfId); $req.Headers.Add('CF-Access-Client-Secret', $d.CfSecreto) }
        if ($cuerpo) {
            $req.ContentType = 'application/json; charset=utf-8'; $req.ContentLength = $cuerpo.Length
            $req.ServicePoint.Expect100Continue = $false
            $s = $req.GetRequestStream()
            try { $s.Write($cuerpo, 0, $cuerpo.Length) } finally { $s.Close() }
        }
        $resp = $req.GetResponse()
    } catch {
        $ex = $_.Exception
        while ($ex -and -not ($ex -is [Net.WebException])) { $ex = $ex.InnerException }
        if ($ex -and $ex.Response) { $resp = $ex.Response }
        else { return [pscustomobject]@{ Codigo = 0; Cuerpo = ''; Ubicacion = ''; Error = $_.Exception.Message } }
    }
    try {
        $texto = ''
        try { $texto = (New-Object IO.StreamReader($resp.GetResponseStream())).ReadToEnd() } catch {}
        return [pscustomobject]@{ Codigo = [int]$resp.StatusCode; Cuerpo = $texto; Ubicacion = [string]$resp.Headers['Location']; Error = '' }
    } finally { $resp.Close() }
}

function Probar-Dashboard([string]$url) {
    # Revisa, en orden: direccion, nombre (DNS), puerto (TCP) y GET /api/v1/ping con el token y las cabeceras de
    # Cloudflare Access del pendrive. Problemas de red = aviso (los reportes quedan en el pendrive); problemas de
    # configuracion (token, Access, otra pagina) = error. Devuelve $true si el dashboard acepta los reportes.
    $url = ([string]$url).Trim().TrimEnd('/')
    $u = $null
    if (-not [Uri]::TryCreate($url, [UriKind]::Absolute, [ref]$u) -or $u.Scheme -notin 'http', 'https') {
        Falla "Direccion no valida: '$url' (debe empezar con http:// o https://)"; return $false
    }
    $ips = @()
    try { $ips = @([Net.Dns]::GetHostAddresses($u.Host) | ForEach-Object { $_.IPAddressToString }) } catch {}
    if (-not $ips.Count) { Aviso "No se encuentra el nombre $($u.Host) (DNS): revisa la direccion o si la red bloquea ese sitio"; return $false }
    Info "$($u.Host) = $($ips -join ', ')"
    $tcp = New-Object Net.Sockets.TcpClient
    $conecta = $false
    try { $conecta = $tcp.ConnectAsync($u.Host, $u.Port).Wait(5000) -and $tcp.Connected } catch {} finally { $tcp.Close() }
    if (-not $conecta) { Aviso "Sin conexion con $($u.Host) puerto $($u.Port): servidor apagado, o la red o un firewall lo bloquean"; return $false }
    Info "Puerto $($u.Port) abierto"

    $r = Invoke-HttpDashboard "$url/api/v1/ping"
    $c = $r.Codigo
    if ($c -eq 200 -and $r.Cuerpo -match '"servicio"\s*:\s*"labsetup-dashboard"') {
        $v = if ($r.Cuerpo -match '"version"\s*:\s*"([^"]+)"') { $Matches[1] } else { '?' }
        OK "Dashboard $url responde y acepta el token (version $v): los reportes se enviaran solos"
        return $true
    }
    if ($c -eq 0) { Aviso "No hay respuesta de $url ($($r.Error))"; return $false }
    if ($c -in 301, 302, 303, 307, 308) {
        if ($r.Ubicacion -match 'cloudflareaccess\.com') {
            Falla "Cloudflare Access pide iniciar sesion: falta el token de servicio (config\secretos.json: cfAccessClientId y cfAccessClientSecret) o la politica de Access no tiene la accion Service Auth"
        } else { Falla "El servidor redirige a '$($r.Ubicacion)': revisa la direccion (http o https)" }
        return $false
    }
    switch ($c) {
        200 { Falla "Responde otra pagina, no el dashboard (filtro web de la red, portal o direccion equivocada)" }
        401 { Falla "El dashboard rechaza el token: el del pendrive (config\secretos.json, dashboard.token) no es el LABSETUP_TOKEN del servidor" }
        403 {
            if ($r.Cuerpo -match 'API est') { Aviso "El dashboard tiene la API desactivada: los reportes quedan en el pendrive para subirlos a mano" }
            elseif ($r.Cuerpo -match 'Acceso denegado') { Falla "El dashboard rechaza la credencial de Cloudflare Access: revisa LABSETUP_CF_EQUIPO y LABSETUP_CF_AUD en el servidor" }
            else { Falla "Acceso prohibido (HTTP 403): revisa el token de servicio de Cloudflare Access en config\secretos.json y la politica de la aplicacion" }
        }
        404 { Falla "Llega a un servidor que no es el dashboard de LabSetup (HTTP 404): revisa la direccion" }
        { $_ -in 502, 503, 504, 520, 521, 522, 523, 524, 530 } { Aviso "El servidor o Cloudflare no llegan al dashboard (HTTP $c): revisa que el contenedor y el tunel (cloudflared) esten corriendo" }
        default { Falla "Respuesta inesperada del dashboard (HTTP $c)" }
    }
    return $false
}
