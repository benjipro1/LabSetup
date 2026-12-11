# Red.ps1 - red de la sala (Wi-Fi o cable), controladores de dominio, hora y nombres en uso.

function Test-RedLista {
    # Hay una interfaz conectada con IPv4 valida (no APIPA 169.254) y ruta por defecto
    $rutas = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue
    foreach ($r in $rutas) {
        $ips = Get-NetIPAddress -InterfaceIndex $r.InterfaceIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue |
               Where-Object { $_.IPAddress -notmatch '^169\.254\.' -and $_.AddressState -eq 'Preferred' }
        if ($ips) { return $true }
    }
    return $false
}

function Test-Dominio([string]$fqdn) {
    # Resolver el nombre no basta (algunos DNS devuelven una IP de bloqueo del filtro web): se buscan los
    # controladores de dominio por SRV y se prueba conexion real al puerto LDAP (389).
    $srv = Resolve-DnsName "_ldap._tcp.dc._msdcs.$fqdn" -Type SRV -QuickTimeout -ErrorAction SilentlyContinue 2>$null
    $ips = $srv | Where-Object { $_.Type -eq 'A' } | Select-Object -ExpandProperty IPAddress -Unique
    foreach ($ip in $ips) {
        $tcp = New-Object Net.Sockets.TcpClient
        try { if ($tcp.ConnectAsync($ip, 389).Wait(1500) -and $tcp.Connected) { return $true } } catch {} finally { $tcp.Close() }
    }
    return $false
}

function Test-Conectividad($sala) {
    if ($sala.Dominio.Unir) { return (Test-Dominio $sala.Dominio.Fqdn) }
    return (Test-RedLista)
}

function Conectar-Red($sala) {
    # Wi-Fi: perfil para todos los usuarios y conexion automatica (asi el equipo se conecta antes de iniciar
    # sesion: necesario para el primer inicio de sesion de dominio y el Autologon). Cable: solo esperar red.
    $destino = if ($sala.Dominio.Unir) { "el dominio $($sala.Dominio.Fqdn)" } else { 'la red' }
    if ($sala.Red.Tipo -eq 'cable') {
        Paso "Red por cable"
        for ($i = 0; $i -lt 20; $i++) {
            if (Test-Conectividad $sala) { OK "Conectado: $destino responde"; return $true }
            if ($i -eq 0) { Write-Host "  Revisa que el cable de red este conectado." }
            Write-Host "  esperando red... ($($i*3)s)"
            Start-Sleep -Seconds 3
        }
        Falla "No se pudo llegar a $destino por cable"
        return $false
    }

    $ssid = $sala.Red.Ssid
    Paso "Red Wi-Fi ($ssid)"
    $svc = Get-Service WlanSvc -ErrorAction SilentlyContinue
    if (-not $svc) { Falla "Este equipo no tiene servicio Wi-Fi (WlanSvc). Si la sala usa cable, cambia la red de la sala a 'cable'."; return $false }
    if ($svc.Status -ne 'Running') { Set-Service WlanSvc -StartupType Automatic; Start-Service WlanSvc; Start-Sleep 3 }

    # Tarjeta Wi-Fi deshabilitada = "No hay ninguna interfaz inalambrica en el sistema"
    $wifi = Get-NetAdapter -Physical -ErrorAction SilentlyContinue | Where-Object { $_.NdisPhysicalMedium -eq 9 -or $_.Name -match 'Wi-?Fi|WLAN|Inal' }
    if (-not $wifi) { Aviso "No se detecta tarjeta Wi-Fi (driver?)" }
    foreach ($a in $wifi | Where-Object Status -eq 'Disabled') {
        Aviso "Habilitando adaptador $($a.Name)"; Enable-NetAdapter -Name $a.Name -Confirm:$false; Start-Sleep 5
    }

    $clave = Get-ClaveRed $ssid
    if (-not $clave) {
        Aviso "No hay clave para '$ssid' en secretos.json (redes): se intenta con el perfil que ya tenga el equipo."
    } else {
        $n = [Security.SecurityElement]::Escape($ssid)
        $k = [Security.SecurityElement]::Escape($clave)
        $archivo = Join-Path $env:TEMP "wifi_$([guid]::NewGuid().ToString('N')).xml"
        $script:Temporales.Add($archivo)
        @"
<?xml version="1.0"?>
<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1">
    <name>$n</name>
    <SSIDConfig><SSID><name>$n</name></SSID><nonBroadcast>false</nonBroadcast></SSIDConfig>
    <connectionType>ESS</connectionType>
    <connectionMode>auto</connectionMode>
    <MSM><security>
        <authEncryption><authentication>WPA2PSK</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption>
        <sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>$k</keyMaterial></sharedKey>
    </security></MSM>
</WLANProfile>
"@ | Set-Content $archivo -Encoding UTF8
        # La salida de netsh no se muestra tal cual (tildes en otra codificacion y avisos de ubicacion):
        # mensajes propios y el texto de netsh solo si falla.
        $r = Invoke-Netsh "wlan add profile filename=`"$archivo`" user=all"
        Limpiar   # no dejar la clave del Wi-Fi en disco ni un segundo mas de lo necesario
        if ($r.Codigo -eq 0) { OK "Perfil Wi-Fi $ssid guardado (todos los usuarios, conexion automatica)" }
        else { Aviso "No se pudo guardar el perfil Wi-Fi: $($r.Texto)" }
    }

    if (Test-Conectividad $sala) { OK "Conectado: $destino responde"; return $true }
    $r = Invoke-Netsh "wlan connect name=`"$ssid`""
    if ($r.Codigo -eq 0) { Write-Host "  Conectando a $ssid..." } else { Aviso "netsh no pudo conectar: $($r.Texto)" }
    for ($i = 0; $i -lt 20; $i++) {
        Start-Sleep -Seconds 3
        if (Test-Conectividad $sala) { OK "Conectado: $destino responde"; return $true }
        Write-Host "  esperando red... ($($i*3)s)"
    }
    Falla "No se pudo llegar a $destino por $ssid"
    return $false
}

function Get-DCValidos([string]$fqdn) {
    # El DNS a veces devuelve para algun controlador de dominio una IP publica que no es interna. Si Windows
    # elige ese DC al unirse, la contrasena "no es correcta" o sale "acceso de invitados no autenticado".
    # Se devuelven solo los DC con IP interna que responden de verdad por LDAP (389) y SMB (445).
    $srv = Resolve-DnsName "_ldap._tcp.dc._msdcs.$fqdn" -Type SRV -QuickTimeout -ErrorAction SilentlyContinue 2>$null |
           Where-Object { $_.Type -eq 'SRV' }
    $validos = @()
    foreach ($s in $srv) {
        $ips = @(Resolve-DnsName $s.NameTarget -Type A -QuickTimeout -ErrorAction SilentlyContinue 2>$null | Where-Object { $_.Type -eq 'A' } | ForEach-Object { $_.IPAddress })
        $ok = $false
        foreach ($ip in $ips) {
            if ($ip -notmatch '^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)') { continue }
            $puertos = foreach ($p in 389, 445) {
                $tcp = New-Object Net.Sockets.TcpClient
                try { $tcp.ConnectAsync($ip, $p).Wait(1500) -and $tcp.Connected } catch { $false } finally { $tcp.Close() }
            }
            if ($puertos -notcontains $false) { $ok = $true }
        }
        Info "DC $($s.NameTarget) -> $(if ($ips) { $ips -join ', ' } else { 'sin IP' })  [$(if ($ok) { 'OK' } else { 'descartado' })]"
        if ($ok) { $validos += $s.NameTarget }
    }
    return $validos
}

function Sincronizar-Hora([string]$dc) {
    # Un clon con el reloj desfasado > 5 min no puede autenticarse (Kerberos) y el error sale como
    # "contrasena incorrecta" o "acceso de invitados". Si la diferencia con el DC pasa de 60 s, se corrige.
    if (-not $dc) { return }
    $salida = w32tm /stripchart /computer:$dc /samples:1 /dataonly 2>&1 | Out-String
    $m = [regex]::Match($salida, '([+-]\d+[.,]\d+)s')
    if (-not $m.Success) { Aviso "No se pudo medir la hora contra $dc (NTP no respondio)"; return }
    $dif = [double]($m.Groups[1].Value -replace ',', '.')   # positivo = el DC va adelantado
    Info "Diferencia de hora con $dc : $([Math]::Round($dif, 1)) s"
    if ([Math]::Abs($dif) -gt 60) {
        Aviso "Reloj desfasado $([Math]::Round($dif / 60, 1)) min: se corrige antes de unir al dominio."
        try { Set-Date -Adjust ([TimeSpan]::FromSeconds($dif)) -ErrorAction Stop | Out-Null; OK "Hora corregida: $(Get-Date -Format 'HH:mm:ss')" }
        catch { Aviso "No se pudo corregir la hora: $($_.Exception.Message)" }
    }
}

function Test-NombreEnUso([string]$nombre, [string]$fqdn) {
    # Devuelve la IP si el nombre esta en el DNS del dominio Y ese equipo responde (SMB 445 o RDP 3389).
    # Que solo exista en DNS/AD no basta: es normal al reclonar el mismo puesto.
    if ($nombre -eq $env:COMPUTERNAME) { return $null }
    $propias = @(Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue | ForEach-Object { $_.IPAddress })
    $ips = @(Resolve-DnsName "$nombre.$fqdn" -Type A -QuickTimeout -ErrorAction SilentlyContinue 2>$null |
             Where-Object { $_.Type -eq 'A' } | ForEach-Object { $_.IPAddress })
    foreach ($ip in $ips) {
        if ($propias -contains $ip) { continue }
        foreach ($puerto in 445, 3389) {
            $tcp = New-Object Net.Sockets.TcpClient
            try { if ($tcp.ConnectAsync($ip, $puerto).Wait(1500) -and $tcp.Connected) { return $ip } } catch {} finally { $tcp.Close() }
        }
    }
    return $null
}
