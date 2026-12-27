# Fases.ps1 - eleccion de sala, fase 1 (red, nombre, dominio), fase 2 (cuentas, modulos, programas,
# Deep Freeze), fase 3 (verificar) y comprobacion del pendrive.

# ------------------------------------------------------------------ salas
function Mostrar-Sala($sala) {
    $ej = Nombre-Equipo $sala '1'
    Write-Host ""
    Write-Host "  Sala        : $($sala.Id) - $($sala.Nombre)" -ForegroundColor White
    Write-Host "  Equipos     : $ej ... $(Nombre-Equipo $sala ([string]$sala.Cantidad))$(if ($sala.NumProfesor) { "   profesor: $(Nombre-Equipo $sala $sala.NumProfesor)" })"
    Write-Host "  Red         : $(if ($sala.Red.Tipo -eq 'wifi') { "Wi-Fi $($sala.Red.Ssid)" } else { 'cable' })"
    Write-Host "  Dominio     : $(if ($sala.Dominio.Unir) { "$($sala.Dominio.Fqdn)$(if ($sala.Dominio.OU) { " (OU $($sala.Dominio.OU))" })" } else { 'no (grupo de trabajo)' })"
    Write-Host "  Autologon   : alumnos $(Valor $sala.AutoAlumno 'no') / profesor $(Valor $sala.AutoProfesor 'no')"
    $mods = @()
    if ($sala.NetSupport.Activo) { $mods += "NetSupport ($($sala.NetSupport.RoomSpec))" }
    if ($sala.Office.Activo)     { $mods += "Office ($($sala.Office.Claves))" }
    if ($sala.DeepFreeze.Activo) { $mods += "Deep Freeze" }
    Write-Host "  Modulos     : $(if ($mods) { $mods -join ', ' } else { 'ninguno' })"
    Write-Host "  Programas   : $(if ($sala.Programas) { ($sala.Programas | ForEach-Object { $_.Id }) -join ', ' } else { 'ninguno' })"
    if ($sala.ConfiguradaPor) { Write-Host "  Configurada por: $($sala.ConfiguradaPor)" -ForegroundColor DarkGray }
}

function Elegir-Sala([string]$sugerida) {
    Write-Host "`nSalas en este pendrive:"
    foreach ($s in $script:Cfg.Salas) {
        Write-Host ("  {0,-8} {1,-32} {2}xx  ({3} equipos)" -f $s.Id, $s.Nombre, $s.Prefijo, $s.Cantidad)
    }
    while ($true) {
        $txt = if ($sugerida) { "Sala [Enter = $sugerida]" } else { "Sala" }
        $r = (Read-Host $txt).Trim()
        if (-not $r -and $sugerida) { $r = $sugerida }
        $s = Get-Sala $r
        if ($s) { return $s }
        Write-Host "  [!] La sala '$r' no esta en este pendrive" -ForegroundColor Yellow
    }
}

function Pedir-Numero($sala, [string]$sugerido) {
    $ayuda = "1-$($sala.Cantidad) = alumnos$(if ($sala.NumProfesor) { ", $($sala.NumProfesor) = profesor" })"
    while ($true) {
        $txt = if ($sugerido) { "Numero de equipo ($ayuda) [Enter = $sugerido]" } else { "Numero de equipo ($ayuda)" }
        $n = (Read-Host $txt).Trim()
        if (-not $n -and $sugerido) { $n = $sugerido }
        if (Test-NumeroValido $sala $n) { return $n.PadLeft($sala.Digitos, '0') }
        Write-Host "  [!] Numero invalido para esta sala ($ayuda)" -ForegroundColor Yellow
    }
}

function Confirmar-Sala {
    # Fase 2 y 3: la sala y el numero salen del nombre del equipo, pero SIEMPRE se confirman
    $det = Get-SalaDeEquipo $env:COMPUTERNAME
    if ($det) {
        Mostrar-Sala $det.Sala
        Write-Host "  Este equipo : $env:COMPUTERNAME (numero $($det.Numero)$(if (Test-EsProfesor $det.Sala $det.Numero) { ', PC del PROFESOR' }))" -ForegroundColor White
        if (Confirmar "Es la sala correcta?") { return $det }
    } else {
        Aviso "El nombre '$env:COMPUTERNAME' no corresponde a ninguna sala de este pendrive (falta la fase 1?)"
    }
    while ($true) {
        $s = Elegir-Sala $null
        Mostrar-Sala $s
        $n = Pedir-Numero $s $null
        if (Confirmar "Confirmar sala $($s.Id), equipo $n?") { return [pscustomobject]@{ Sala = $s; Numero = $n } }
    }
}

# ------------------------------------------------------------------ fase 1
function Reiniciar-Ahora([string[]]$mensajes, [int]$segundos = 15) {
    # Reinicio intencional: se archiva el registro ANTES de la cuenta regresiva (cancelar con Ctrl+C ya no
    # deja una marca de "cortado")
    Quitar-Marca
    Archivar-Log ($script:Errores -gt 0)
    Write-Host ""
    $mensajes | ForEach-Object { Write-Host "  $_" -ForegroundColor Yellow }
    Write-Host "`nReiniciando en $segundos segundos... (Ctrl+C para cancelar)" -ForegroundColor Yellow
    Start-Sleep -Seconds $segundos
    Restart-Computer -Force
    exit 0
}

function Fase1 {
    $script:FaseLog = 'F1'
    Paso "FASE 1 - Red, nombre y dominio"
    if (-not $script:Cfg.Salas) { Falla "No hay salas en este pendrive"; Salir 1 }
    $cs  = Get-CimInstance Win32_ComputerSystem
    $det = Get-SalaDeEquipo $env:COMPUTERNAME

    if ($cs.PartOfDomain) {
        if ($det) {
            Fijar-Sala $det.Sala
            Aviso "Este equipo ya esta en $($cs.Domain) como $env:COMPUTERNAME (sala $($det.Sala.Id)). Pasa directo a la fase 2."
            Salir
        }
        # Quedo unido con el nombre del clon: hay que sacarlo y volver a unirlo
        Aviso "El equipo esta en $($cs.Domain) pero con un nombre que no es de ninguna sala ($env:COMPUTERNAME)."
        Aviso "Se saca del dominio y se reinicia; despues ejecuta la fase 1 de nuevo."
        if (-not (Confirmar "Sacar del dominio ahora?")) { Salir }
        $cred = Get-Credential -Message "Credenciales de dominio para sacar el equipo de $($cs.Domain)"
        if (-not $cred) { Salir 1 }
        try { Remove-Computer -UnjoinDomainCredential $cred -WorkgroupName "WORKGROUP" -Force -ErrorAction Stop; OK "Fuera del dominio" }
        catch { Falla $_.Exception.Message; Salir 1 }
        Limpiar
        Reiniciar-Ahora @("Despues del reinicio abre INICIAR.bat y elige la fase 1.") 10
    }

    # 1) Sala (define la red, el nombre y el dominio)
    $sala = Elegir-Sala $(if ($det) { $det.Sala.Id })
    Fijar-Sala $sala
    Mostrar-Sala $sala

    # 2) Red
    if (-not (Conectar-Red $sala)) { Salir 1 }

    # 3) Nombre
    $num    = Pedir-Numero $sala $(if ($det -and $det.Sala.Id -eq $sala.Id) { $det.Numero })
    $nombre = Nombre-Equipo $sala $num
    $prof   = Test-EsProfesor $sala $num
    $script:TipoEquipo  = if ($prof) { 'profesor' } else { 'alumno' }
    $script:NombreNuevo = $nombre
    Guardar-Marca
    Write-Host "`n  Sala   : $($sala.Id)`n  Equipo : $num`n  Tipo   : $(if ($prof) { 'PC PROFESOR' } else { 'Alumno' })`n  Nombre : $nombre" -ForegroundColor White
    Write-Host "  Dominio: $(if ($sala.Dominio.Unir) { $sala.Dominio.Fqdn } else { 'no se une (grupo de trabajo)' })" -ForegroundColor White
    if (-not (Confirmar "Es correcto?")) { Salir }

    $cuenta = Get-CuentaAutologon $sala $prof
    $despues = @(if ($cuenta -and -not (Split-Cuenta $cuenta).Local) { "Tras el reinicio: 'Otro usuario' -> $cuenta" }
                 "Despues abre INICIAR.bat de nuevo (fase 2).")

    if (-not $sala.Dominio.Unir) {
        if ($nombre -eq $env:COMPUTERNAME) { OK "El equipo ya se llama $nombre. Pasa directo a la fase 2."; Salir }
        Paso "Renombrando a $nombre"
        try { Rename-Computer -NewName $nombre -Force -ErrorAction Stop; OK "Nombre pendiente: $nombre (se aplica al reiniciar)" }
        catch { Falla $_.Exception.Message; Salir 1 }
        Limpiar
        Reiniciar-Ahora $despues
    }

    # 4) Dominio. Nombre duplicado: si OTRO equipo encendido ya usa ese nombre, unir este le "roba" la cuenta
    #    en AD y ese otro PC pierde el dominio (un numero mal escrito provocaria eso).
    $dup = Test-NombreEnUso $nombre $sala.Dominio.Fqdn
    if ($dup) {
        Write-Host ""
        Write-Host "  [!] ATENCION: hay un equipo ENCENDIDO en la red con el nombre $nombre ($dup)." -ForegroundColor Red
        Write-Host "      Si continuas, ese otro equipo puede quedar fuera del dominio." -ForegroundColor Red
        Write-Host "      Continua SOLO si este PC reemplaza a ese puesto (por ejemplo, es el mismo PC reclonado)." -ForegroundColor Yellow
        if (-not (Confirmar "Revisaste el numero y quieres usar $nombre igual?")) { Salir }
    }
    $cred = Get-Credential -Message "Credenciales para unir a $($sala.Dominio.Fqdn) (usuario@dominio o DOMINIO\usuario)"
    if (-not $cred) { Falla "Sin credenciales"; Salir 1 }

    # Primero se renombra (sin reiniciar) y despues se une YA con el nombre nuevo (JoinWithNewName).
    # Unir y renombrar en un solo paso (-NewName) falla con "La cuenta ya existe" si el equipo ya existia en AD.
    Paso "Renombrando a $nombre"
    if ($nombre -ne $env:COMPUTERNAME) {
        try { Rename-Computer -NewName $nombre -Force -ErrorAction Stop; OK "Nombre pendiente: $nombre" }
        catch { Falla $_.Exception.Message; Salir 1 }
    } else { OK "Ya se llama $nombre" }

    Paso "Uniendo a $($sala.Dominio.Fqdn) como $nombre"
    $params = @{ DomainName = $sala.Dominio.Fqdn; Credential = $cred; Options = 'JoinWithNewName', 'AccountCreate'; Force = $true; ErrorAction = 'Stop' }
    if ($sala.Dominio.OU) { $params.OUPath = $sala.Dominio.OU }
    Write-Host "  Buscando un controlador de dominio valido..."
    $dcs = @(Get-DCValidos $sala.Dominio.Fqdn)
    if (-not $dcs) { Aviso "Ningun controlador de dominio respondio con IP interna: se intenta sin elegir DC (puede fallar)."; $dcs = @($null) }
    Sincronizar-Hora $dcs[0]
    $intentos = [Math]::Min($dcs.Count, 2)   # maximo 2 intentos: no bloquear la cuenta si la clave SI esta mal
    $unido = $false
    for ($i = 0; $i -lt $intentos -and -not $unido; $i++) {
        if ($dcs[$i]) { $params.Server = $dcs[$i]; Write-Host "  Intento $($i+1): usando $($dcs[$i])" } else { $params.Remove('Server') }
        try {
            Add-Computer @params
            $unido = $true
            OK "Unido al dominio como $nombre$(if ($dcs[$i]) { " (via $($dcs[$i]))" }) - si ya existia en AD, se reutilizo la cuenta"
        } catch {
            $msg = $_.Exception.Message
            $reintentable = $msg -match 'contrase|password|invitado|guest|RPC|servidor|server|red |network|no se encuentra la ruta'
            if ($reintentable -and $i + 1 -lt $intentos) {
                Aviso "Fallo contra $($dcs[$i]): $msg"
                Aviso "Reintentando con otro controlador de dominio..."
                continue
            }
            Falla $msg
            if ($msg -match 'existe|exists|reutiliz|re-us') {
                Aviso "$nombre ya existe en AD y la politica no deja reutilizarlo con esta cuenta."
                Aviso "Borra el equipo $nombre en Active Directory (o usa una cuenta con permiso) y repite la fase 1."
            } elseif ($msg -match 'contrase|password|invitado|guest') {
                Aviso "Si la clave es la de siempre, probablemente NO es la clave: el equipo hablo con un servidor que no es"
                Aviso "el controlador de dominio (DNS devolvio una IP equivocada). Reinicia y repite la fase 1."
                Aviso "Si vuelve a fallar varias veces seguidas, revisa la clave (y que la cuenta no este bloqueada)."
            }
            Salir 1
        }
    }
    Limpiar
    Reiniciar-Ahora $despues
}

# ------------------------------------------------------------------ fase 2
function Configurar-Autologon($cuenta, [string]$clave) {
    Paso "Autologon ($($cuenta.Texto))"
    $exe = Join-Path $script:Cfg.DirProgramas 'autologon\Autologon64.exe'
    if (-not (Test-Path $exe)) { Falla "No se encontro $exe"; return }
    $p = Start-Process $exe -ArgumentList "`"$($cuenta.Usuario)`" `"$($cuenta.Dominio)`" `"$clave`" /accepteula" -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -eq 0) { OK "Autologon configurado" } else { Falla "Autologon devolvio codigo $($p.ExitCode)" }
}

function Fase2 {
    $script:FaseLog = 'F2'
    Paso "FASE 2 - Cuentas, modulos y programas"
    $sel = Confirmar-Sala
    $sala = $sel.Sala; $num = $sel.Numero
    Fijar-Sala $sala

    if (Test-Congelado) {
        Falla "Deep Freeze ya esta instalado y el equipo esta CONGELADO: todo lo que se configure se perdera al reiniciar."
        Aviso "Reinicia el equipo descongelado (desde la consola de Faronics) y vuelve a ejecutar la fase 2."
        Salir 1
    }
    $cs = Get-CimInstance Win32_ComputerSystem
    if ($sala.Dominio.Unir) {
        if (-not $cs.PartOfDomain) {
            Aviso "El equipo NO esta en el dominio. Ejecuta la fase 1 primero."
            if (-not (Confirmar "Continuar de todas formas?")) { Salir }
        } else { OK "Equipo $env:COMPUTERNAME en dominio $($cs.Domain)" }
    }

    $prof = Test-EsProfesor $sala $num
    $script:TipoEquipo = if ($prof) { 'profesor' } else { 'alumno' }
    Guardar-Marca

    # Cuenta de Autologon (la clave sale de secretos.json o se pide)
    $cuenta = $null; $clave = ''
    $txtCuenta = Get-CuentaAutologon $sala $prof
    if ($txtCuenta) {
        $cuenta = Split-Cuenta $txtCuenta
        $clave = Get-ClaveCuenta $txtCuenta
        if (-not $clave) {
            $s = Read-Host "Contrasena de $txtCuenta (para el Autologon)" -AsSecureString
            $clave = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($s))
        }
        $esperado = "$($cuenta.Dominio)\$($cuenta.Usuario)"
        if ($cs.UserName -ne $esperado) {
            Aviso "La sesion abierta es '$($cs.UserName)', se esperaba '$esperado'."
            if (-not (Confirmar "Continuar de todas formas?")) { Salir }
        } else { OK "Sesion iniciada como $esperado" }
    }

    # Programas que aplican a este tipo de equipo
    $progs = New-Object System.Collections.Generic.List[object]
    foreach ($p in $sala.Programas) {
        if (-not (Test-Aplica $p.AplicaA $prof)) { $script:EstadoProgramas[$p.Id] = 'omitido'; continue }
        try { $progs.Add((Get-Programa $p.Id)) }
        catch { Falla "Programa $($p.Id): $($_.Exception.Message)"; $script:EstadoProgramas[$p.Id] = 'error' }
    }
    $usarNSS = $sala.NetSupport.Activo -and (-not $prof -or $sala.NetSupport.Tutor)
    $usarDF  = $sala.DeepFreeze.Activo -and (-not $prof -or $sala.DeepFreeze.EnProfesor)

    Write-Host ""
    Write-Host "  Tipo        : $(if ($prof) { 'PC PROFESOR' } else { 'Alumno' })" -ForegroundColor White
    Write-Host "  Autologon   : $(if ($cuenta) { $cuenta.Texto } else { 'no' })" -ForegroundColor White
    Write-Host "  NetSupport  : $(if ($usarNSS) { if ($prof) { "Tutor ($($sala.NetSupport.RoomSpec))" } else { "alumno en $($sala.NetSupport.RoomSpec)" } } else { 'no' })" -ForegroundColor White
    Write-Host "  Office      : $(if ($sala.Office.Activo) { "activar claves '$($sala.Office.Claves)'" } else { 'no' })" -ForegroundColor White
    Write-Host "  Programas   : $(if ($progs.Count) { ($progs | ForEach-Object { $_.Nombre }) -join ', ' } else { 'ninguno' })" -ForegroundColor White
    Write-Host "  Deep Freeze : $(if ($usarDF) { Split-Path $sala.DeepFreeze.Instalador -Leaf } else { 'no' })" -ForegroundColor White
    if ($progs | Where-Object { $_.Tipo -eq 'asistente' }) { Write-Host "  (hay programas con asistente: tendras que completarlos en pantalla)" -ForegroundColor Yellow }
    if (-not (Confirmar "Iniciar? (termina reiniciando el equipo)")) { Salir }

    if (-not (Conectar-Red $sala)) { Aviso "Sin red: la activacion de Office y Deep Freeze pueden fallar" }
    $ctx = Nuevo-Contexto $sala $num $prof

    if ($cuenta) { Invoke-Modulo 'autologon' { Configurar-Autologon $cuenta $clave } } else { $script:EstadoModulos['autologon'] = 'omitido' }
    if ($usarNSS) { Invoke-Modulo 'netsupport' { Instalar-NetSupport $sala $prof } } else { $script:EstadoModulos['netsupport'] = 'omitido' }
    if ($sala.Office.Activo) { Invoke-Modulo 'office' { Activar-Office $sala } } else { $script:EstadoModulos['office'] = 'omitido' }
    foreach ($p in $progs) { Invoke-Modulo $p.Id -Programa { Instalar-Programa $p $sala $ctx $prof } }

    Paso "Limpiando lo generado por el motor"
    Limpiar
    OK "Equipo limpio (el registro queda solo en el pendrive)"

    if (-not $usarDF) {
        $script:EstadoModulos['deepfreeze'] = 'omitido'
        if ($script:Errores -gt 0) { Aviso "Hubo $($script:Errores) error(es): revisa lo marcado en rojo antes de reiniciar." }
        Quitar-Marca
        Archivar-Log ($script:Errores -gt 0)
        Write-Host "`nEquipo listo (sin Deep Freeze)." -ForegroundColor Green
        if ($prof -and $usarNSS) { Write-Host "Recuerda asociar el Tutor a la sala $($sala.NetSupport.RoomSpec)." -ForegroundColor Yellow }
        Read-Host "Presiona Enter para reiniciar"
        Restart-Computer -Force
        exit 0
    }

    if ($script:Errores -gt 0) {
        Write-Host ""
        Aviso "Hubo $($script:Errores) error(es). Si instalas Deep Freeze ahora, el equipo queda congelado asi."
        if (-not (Confirmar "Instalar Deep Freeze igual?")) { Salir 1 }
    }
    Paso "Deep Freeze - $(Split-Path $sala.DeepFreeze.Instalador -Leaf) (reinicia solo)"
    if (-not (Test-Path $sala.DeepFreeze.Instalador)) { Falla "No esta el instalador $($sala.DeepFreeze.Instalador)"; Salir 1 }
    Write-Host "  NO retires el pendrive hasta que el equipo se reinicie." -ForegroundColor Yellow
    $script:EstadoModulos['deepfreeze'] = 'lanzado'
    Quitar-Marca      # Deep Freeze reinicia el equipo: es un final normal
    Archivar-Log ($script:Errores -gt 0)
    Instalar-DeepFreeze $sala
}

# ------------------------------------------------------------------ fase 3
function Fase3 {
    # Revisa un equipo ya configurado (ideal: despues del reinicio de Deep Freeze). Solo lee, salvo Office:
    # si falta activarlo y el equipo esta DESCONGELADO, ofrece activarlo en el momento.
    $script:FaseLog = 'F3'
    Paso "FASE 3 - Verificar equipo"
    $sel = Confirmar-Sala
    $sala = $sel.Sala; $num = $sel.Numero
    Fijar-Sala $sala
    $prof = Test-EsProfesor $sala $num
    $script:TipoEquipo = if ($prof) { 'profesor' } else { 'alumno' }
    $congelado = Test-Congelado
    Write-Host "  Tipo: $(if ($prof) { 'PC PROFESOR' } else { 'Alumno' })   Deep Freeze: $(if ($congelado) { 'CONGELADO' } else { 'no congelado' })"

    Paso "Nombre y dominio"
    $det = Get-SalaDeEquipo $env:COMPUTERNAME
    if ($det -and $det.Sala.Id -eq $sala.Id) { OK "Nombre $env:COMPUTERNAME" }
    else { Falla "Nombre $env:COMPUTERNAME no sigue el formato de la sala ($($sala.Prefijo) + $($sala.Digitos) digitos)" }
    $cs = Get-CimInstance Win32_ComputerSystem
    if ($sala.Dominio.Unir) {
        if ($cs.PartOfDomain) {
            $canal = try { Test-ComputerSecureChannel -ErrorAction Stop } catch { $null }
            if ($canal -eq $true)      { OK "En dominio $($cs.Domain) (relacion de confianza OK)" }
            elseif ($canal -eq $false) { Falla "En dominio $($cs.Domain) pero la relacion de confianza esta ROTA (otro PC con el mismo nombre?)" }
            else                       { Aviso "En dominio $($cs.Domain) (no se pudo comprobar la confianza: sin red?)" }
        } else { Falla "El equipo NO esta en el dominio" }
    } elseif ($cs.PartOfDomain) { Aviso "El equipo esta en $($cs.Domain), pero la sala no usa dominio" }
    else { OK "Grupo de trabajo (la sala no usa dominio)" }

    $txtCuenta = Get-CuentaAutologon $sala $prof
    if ($txtCuenta) {
        Invoke-Modulo 'autologon' {
            Paso "Autologon"
            $c = Split-Cuenta $txtCuenta
            $wl = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon' -ErrorAction SilentlyContinue
            if ($wl.AutoAdminLogon -ne '1') { Falla "Autologon DESACTIVADO" }
            elseif ($wl.DefaultUserName -ne $c.Usuario -or $wl.DefaultDomainName -ne $c.Dominio) {
                Falla "Autologon con $($wl.DefaultDomainName)\$($wl.DefaultUserName), se esperaba $($c.Dominio)\$($c.Usuario)"
            } else { OK "Autologon $($wl.DefaultDomainName)\$($wl.DefaultUserName)" }
        }
    } else { $script:EstadoModulos['autologon'] = 'omitido' }

    if ($sala.NetSupport.Activo -and (-not $prof -or $sala.NetSupport.Tutor)) {
        Invoke-Modulo 'netsupport' { Paso "NetSupport"; Verificar-NetSupport $sala $prof }
    } else { $script:EstadoModulos['netsupport'] = 'omitido' }

    if ($sala.Office.Activo) { Invoke-Modulo 'office' { Paso "Office"; Verificar-Office $sala $congelado } }
    else { $script:EstadoModulos['office'] = 'omitido' }

    foreach ($p in $sala.Programas) {
        if (-not (Test-Aplica $p.AplicaA $prof)) { $script:EstadoProgramas[$p.Id] = 'omitido'; continue }
        Invoke-Modulo $p.Id -Programa {
            Paso "Programa $($p.Id)"
            try {
                $prog = Get-Programa $p.Id
                $v = Test-ProgramaVerificado $prog
                if ($v -eq $true) { OK "$($prog.Nombre) instalado" }
                elseif ($v -eq $false) { Falla "$($prog.Nombre) NO esta instalado ($($prog.VerTipo) '$($prog.VerValor)')" }
                else { Aviso "$($prog.Nombre) no tiene regla de verificacion: revisalo a mano" }
            } catch { Falla $_.Exception.Message }
        }
    }

    Invoke-Modulo 'deepfreeze' { Paso "Deep Freeze"; Verificar-DeepFreeze $sala $prof $congelado }

    Write-Host ""
    if ($script:Errores -eq 0) { Write-Host "  ===== EQUIPO $env:COMPUTERNAME LISTO =====" -ForegroundColor Green }
    else { Write-Host "  ===== EQUIPO $env:COMPUTERNAME CON $($script:Errores) PROBLEMA(S): revisa lo marcado en rojo =====" -ForegroundColor Red }
    Salir 0
}

# ------------------------------------------------------------------ comprobar pendrive (no cambia nada)
function Comprobar-Pendrive {
    Write-Host "===============================================" -ForegroundColor Cyan
    Write-Host "  LabSetup $script:Version - Comprobar pendrive" -ForegroundColor Cyan
    Write-Host "===============================================" -ForegroundColor Cyan
    Write-Host "  Carpeta : $($script:Cfg.Base)"
    Write-Host "  De      : $($script:Cfg.Tecnico)$(if (@($script:Cfg.Operadores).Count -gt 1) { "  (se puede elegir entre $(@($script:Cfg.Operadores).Count) personas al configurar)" })"
    Write-Host "  (solo lee: no cambia nada en este equipo)" -ForegroundColor DarkGray

    Paso "General"
    foreach ($pr in $script:Cfg.Problemas) { Falla $pr }
    if ($script:Cfg.Dashboard.Url) {
        if (-not $script:Cfg.Dashboard.Token) { Aviso "Dashboard $($script:Cfg.Dashboard.Url) sin token (config\secretos.json)" }
        Info "Probando la conexion con el dashboard (en el PC del tecnico puede no haber red: es solo un aviso)..."
        Probar-Dashboard $script:Cfg.Dashboard.Url | Out-Null
    } else { Aviso "Sin dashboard configurado: los reportes quedan en logs\reportes\ para subirlos a mano" }
    $pend = @(Get-ChildItem (Join-Path $script:Cfg.DirLogs 'reportes') -Filter *.json -File -ErrorAction SilentlyContinue).Count
    if ($pend) { Aviso "$pend reporte(s) pendiente(s) de subir al dashboard (logs\reportes\)" }
    if (-not $script:Cfg.Salas) { Falla "No hay salas validas en $($script:Cfg.DirSalas)" }
    $autologon = Join-Path $script:Cfg.DirProgramas 'autologon\Autologon64.exe'
    if (($script:Cfg.Salas | Where-Object { $_.AutoAlumno -or $_.AutoProfesor }) -and -not (Test-Path $autologon)) { Falla "Falta $autologon" }

    foreach ($s in $script:Cfg.Salas) {
        Paso "Sala $($s.Id) - $($s.Nombre)"
        OK "Equipos $(Nombre-Equipo $s '1') ... $(Nombre-Equipo $s ([string]$s.Cantidad))$(if ($s.NumProfesor) { ", profesor $(Nombre-Equipo $s $s.NumProfesor)" })"
        if ($s.Red.Tipo -eq 'wifi') {
            if (Get-ClaveRed $s.Red.Ssid) { OK "Wi-Fi $($s.Red.Ssid) (clave en secretos.json)" } else { Falla "Wi-Fi $($s.Red.Ssid): falta la clave en secretos.json -> redes" }
        } else { OK "Red por cable" }
        if ($s.Dominio.Unir) { OK "Dominio $($s.Dominio.Fqdn) ($($s.Dominio.Netbios))$(if ($s.Dominio.OU) { ", OU $($s.Dominio.OU)" }) - credenciales al ejecutar" }
        else { OK "Sin dominio" }
        foreach ($c in @($s.AutoAlumno, $s.AutoProfesor) | Where-Object { $_ }) {
            if (Get-ClaveCuenta $c) { OK "Autologon $c (clave en secretos.json)" } else { Aviso "Autologon ${c}: sin clave en secretos.json, se pedira al ejecutar" }
        }
        if ($s.NetSupport.Activo) {
            $dn = Get-DirNetSupport
            if (-not (Test-Path (Join-Path $dn 'Setup.exe'))) { Falla "NetSupport: falta programas\netsupport\Setup.exe" }
            if (-not (Get-LicenciaNSS)) { Falla "NetSupport: falta la licencia en secretos.json" }
            $ini = Join-Path $s.Dir 'archivos\netsupport\client32u.ini'
            if ((Test-Path $ini) -and ((Get-Content $ini) -match "^RoomSpec=$([regex]::Escape($s.NetSupport.RoomSpec))$")) { OK "NetSupport $($s.NetSupport.RoomSpec): client32u.ini listo" }
            elseif ((Test-Path (Join-Path $dn 'plantilla-client32u.ini')) -and (Test-Path (Join-Path $dn 'CKSINI.exe'))) { OK "NetSupport $($s.NetSupport.RoomSpec): client32u.ini se genera en el primer PC de la sala" }
            else { Falla "NetSupport $($s.NetSupport.RoomSpec): falta archivos\netsupport\client32u.ini (vuelve a preparar el pendrive)" }
        }
        if ($s.Office.Activo) {
            $n = @(Get-ClavesOffice $s).Count
            if ($n) { OK "Office: $n clave(s) en '$($s.Office.Claves)'" } else { Falla "Office: no hay claves en secretos.json -> office -> '$($s.Office.Claves)'" }
        }
        if ($s.DeepFreeze.Activo) {
            if (Test-Path $s.DeepFreeze.Instalador) { OK "Deep Freeze: $(Split-Path $s.DeepFreeze.Instalador -Leaf)" } else { Falla "Deep Freeze: no esta $($s.DeepFreeze.Instalador)" }
        }
        foreach ($p in $s.Programas) {
            try {
                $prog = Get-Programa $p.Id
                if (-not (Test-Path $prog.Instalador)) { Falla "Programa $($p.Id): no esta $($prog.Instalador)"; continue }
                $faltan = @()
                foreach ($a in $prog.Acciones) {
                    switch (([string]$a.tipo).ToLower()) {
                        'copiar-por-sala' { if (-not (Test-Path (Join-Path $s.Dir "archivos\$($p.Id)\$(([string]$a.archivo) -replace '/', '\')"))) { $faltan += "archivos\$($p.Id)\$($a.archivo) de la sala" } }
                        { $_ -in 'plantilla', 'copiar' } { if (-not (Test-Path (Join-Path $prog.Dir (([string]$a.origen) -replace '/', '\')))) { $faltan += "programas\$($p.Id)\$($a.origen)" } }
                    }
                }
                if ($faltan) { Falla "Programa $($prog.Nombre): faltan $($faltan -join ', ')" }
                else { OK "Programa $($prog.Nombre) ($($prog.Tipo), $($p.AplicaA))" }
            } catch { Falla "Programa $($p.Id): $($_.Exception.Message)" }
        }
    }
    Write-Host ""
    if ($script:Errores) { Write-Host "  RESULTADO: $($script:Errores) error(es) y $($script:Avisos) aviso(s). Corrige lo marcado en rojo antes de ir a la sala." -ForegroundColor Red }
    else { Write-Host "  RESULTADO: pendrive listo ($($script:Avisos) aviso(s))." -ForegroundColor Green }
}

function Probar-Conexion([string]$Url) {
    # PROBAR-CONEXION.bat: prueba una o varias direcciones del dashboard desde este PC (no cambia nada).
    Write-Host "===============================================" -ForegroundColor Cyan
    Write-Host "  LabSetup $script:Version - Probar conexion con el dashboard" -ForegroundColor Cyan
    Write-Host "===============================================" -ForegroundColor Cyan
    Write-Host "  Equipo : $env:COMPUTERNAME"
    $ips = @(Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue | Where-Object { $_.IPAddress -notmatch '^(127\.|169\.254\.)' } | ForEach-Object { $_.IPAddress })
    Write-Host "  IP     : $(if ($ips) { $ips -join ', ' } else { '(sin red)' })"
    $ssid = (netsh wlan show interfaces 2>$null | Select-String '^\s*SSID\s*:' | Select-Object -First 1)
    if ($ssid) { Write-Host "  Wi-Fi  : $(($ssid.ToString() -split ':', 2)[1].Trim())" }
    $d = $script:Cfg.Dashboard
    Write-Host "  Pendrive: $(if ($d.Url) { $d.Url } else { '(sin dashboard)' }), token $(if ($d.Token) { 'si' } else { 'no' }), Cloudflare Access $(if ($d.CfId) { 'si' } else { 'no' })"
    $porDefecto = if ($Url) { $Url } else { $d.Url }
    while ($true) {
        $pregunta = if ($porDefecto) { "`nDireccion a probar [Enter = $porDefecto, 0 = salir]" } else { "`nDireccion a probar (ej. http://192.0.2.10:8080 o https://labsetup.ejemplo.cl; Enter = salir)" }
        $r = ([string](Read-Host $pregunta)).Trim()
        if ($r -eq '0') { break }
        if (-not $r) { $r = $porDefecto }
        if (-not $r) { break }
        Paso "Conexion con $r"
        Probar-Dashboard $r | Out-Null
        $porDefecto = ''
    }
}
