<#
    probar-dashboard.ps1 - Prueba la imagen Docker del dashboard de punta a punta (la usa la CI).

    Uso:
        docker build -f dashboard/Dockerfile -t labsetup-dashboard:prueba .
        tools\probar-dashboard.ps1 [-Imagen labsetup-dashboard:prueba] [-Puerto 18080]

    Levanta contenedores temporales (se borran al final) y prueba:
      - API: token, 201 nuevo, 200 ya existe, 409 otro contenido, 422 invalido o log que no coincide, 413 grande;
        revisiones (se muestra la mas alta).
      - Subir registros: .json y .log, duplicados, archivo malo, log sin reporte.
      - Pantallas, busqueda, ver y descargar el log, exportar CSV y Excel.
      - Distribucion de los puestos de una sala: guardar, validar y quien puede.
      - Modos: usuario y contrasena, API desactivada, Cloudflare Access (confiar y validar).
      - Roles: que puede ver y cambiar un operador, un administrador y alguien bloqueado; historial.
      - Equipos (alertas, ocultar) y archivos (descargar, borrar, plazo).
      - Salas creadas con el asistente, rondas, y un respaldo que se restaura en otro contenedor.
      - Kit base: claves que nunca se muestran, subir por trozos, cortar y seguir, y el respaldo con la llave, sin ella
        y con otra. Programas (subirlos y detectar como se instalan) y salas que dicen que les falta.
      - Importar una carpeta y preparar un pendrive: solo con las claves y los programas de sus salas. Con -GuardarZip <ruta> lo
        deja guardado, para revisarlo en Windows con tools\probar-pendrive.ps1.
    Sale con 1 si algo falla. Funciona en Windows PowerShell 5.1 y en PowerShell 7 (Linux en la CI).
#>
param([string]$Imagen = 'labsetup-dashboard:prueba', [int]$Puerto = 18080, [string]$GuardarZip = '', [string]$Repo = (Split-Path $PSScriptRoot -Parent))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Net.Http
$script:Fallos = 0
function Revisar($nombre, $cond) { if ($cond) { Write-Host "  PASA  $nombre" -ForegroundColor Green } else { Write-Host "  FALLA $nombre" -ForegroundColor Red; $script:Fallos++ } }

$handler = New-Object System.Net.Http.HttpClientHandler
$handler.AllowAutoRedirect = $false
$handler.UseCookies = $false
$http = New-Object System.Net.Http.HttpClient($handler)
$http.Timeout = [TimeSpan]::FromSeconds(30)

function Pedir([string]$metodo, [string]$ruta, $cuerpo = $null, [string]$tipo = 'application/json', [hashtable]$cab = @{}) {
    $m = New-Object System.Net.Http.HttpRequestMessage([System.Net.Http.HttpMethod]::new($metodo), "$script:Base$ruta")
    foreach ($k in $cab.Keys) { [void]$m.Headers.TryAddWithoutValidation($k, [string]$cab[$k]) }
    if ($null -ne $cuerpo) {
        $bytes = if ($cuerpo -is [byte[]]) { $cuerpo } else { [Text.Encoding]::UTF8.GetBytes([string]$cuerpo) }
        $m.Content = New-Object System.Net.Http.ByteArrayContent(, $bytes)
        $m.Content.Headers.TryAddWithoutValidation('Content-Type', $tipo) | Out-Null
    }
    $r = $http.SendAsync($m).GetAwaiter().GetResult()
    $b = $r.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()
    $vals = $null
    $cookie = if ($r.Headers.TryGetValues('Set-Cookie', [ref]$vals)) { @($vals)[0] } else { '' }
    [pscustomobject]@{
        Codigo = [int]$r.StatusCode
        Bytes  = $b
        Texto  = [Text.Encoding]::UTF8.GetString($b)
        Tipo   = [string]$r.Content.Headers.ContentType
        Lugar  = [string]$r.Headers.Location
        Cookie = $cookie
    }
}

function Sha256([byte[]]$b) {
    $h = [Security.Cryptography.SHA256]::Create()
    ([BitConverter]::ToString($h.ComputeHash($b)) -replace '-', '').ToLower()
}

function Nuevo-Reporte([string]$equipo, [string]$fase, [int]$revision, [byte[]]$log, [string]$runId = [guid]::NewGuid().ToString(), [string]$resultado = 'ok') {
    $r = [IO.File]::ReadAllText((Join-Path $Repo 'ejemplos/reporte.ejemplo.json')) | ConvertFrom-Json
    $r.runId = $runId; $r.revision = $revision; $r.equipo = $equipo; $r.fase = $fase; $r.resultado = $resultado
    $r.inicio = (Get-Date).AddMinutes(-8).ToString('yyyy-MM-ddTHH:mm:sszzz'); $r.fin = (Get-Date).ToString('yyyy-MM-ddTHH:mm:sszzz')
    $r.log.archivo = "${equipo}_$fase.log"; $r.log.bytes = $log.Length; $r.log.sha256 = Sha256 $log
    $r
}

function Cuerpo-Api($rep, [byte[]]$log) {
    '{"reporte":' + ($rep | ConvertTo-Json -Depth 8 -Compress) + ',"log":"' + [Convert]::ToBase64String($log) + '"}'
}

function Multipart([object[]]$archivos) {
    # archivos: @(@{ Nombre = 'a.json'; Bytes = [byte[]] }, ...)
    $limite = '----labsetup' + [guid]::NewGuid().ToString('N')
    $ms = New-Object IO.MemoryStream
    foreach ($a in $archivos) {
        $enc = "--$limite`r`nContent-Disposition: form-data; name=`"archivos`"; filename=`"$($a.Nombre)`"`r`nContent-Type: application/octet-stream`r`n`r`n"
        $b = [Text.Encoding]::UTF8.GetBytes($enc); $ms.Write($b, 0, $b.Length)
        $ms.Write($a.Bytes, 0, $a.Bytes.Length)
        $b = [Text.Encoding]::UTF8.GetBytes("`r`n"); $ms.Write($b, 0, $b.Length)
    }
    $b = [Text.Encoding]::UTF8.GetBytes("--$limite--`r`n"); $ms.Write($b, 0, $b.Length)
    @{ Bytes = $ms.ToArray(); Tipo = "multipart/form-data; boundary=$limite" }
}

function Iniciar-Contenedor([string]$nombre, [string[]]$entorno) {
    docker rm -f -v $nombre 2>$null | Out-Null
    $a = @('run', '-d', '--name', $nombre, '-p', "127.0.0.1:${Puerto}:8080")
    foreach ($e in $entorno) { $a += @('-e', $e) }
    $a += $Imagen
    docker @a | Out-Null
    if ($LASTEXITCODE) { throw "No se pudo iniciar $nombre" }
    $script:Base = "http://127.0.0.1:$Puerto"
    for ($i = 0; $i -lt 60; $i++) {
        try { if ((Pedir GET '/salud').Codigo -eq 200) { return } } catch {}
        Start-Sleep -Milliseconds 500
    }
    docker logs $nombre
    throw "El contenedor $nombre no respondio"
}

function Detener-Contenedor([string]$nombre) { docker rm -f -v $nombre 2>$null | Out-Null }

$token = 'token-de-prueba-0123456789abcdef'
$auth = @{ Authorization = "Bearer $token" }
$c1 = 'labsetup-prueba-api'
try {
    # ================================================================ modo red interna (token + usuario)
    Write-Host "`n== API (token) ==" -ForegroundColor Cyan
    Iniciar-Contenedor $c1 @("LABSETUP_TOKEN=$token", 'LABSETUP_USUARIO=operador', 'LABSETUP_CLAVE=clave-de-prueba', 'LABSETUP_SECRETO_SESION=secreto-de-prueba')
    Revisar "ping sin token -> 401" ((Pedir GET '/api/v1/ping').Codigo -eq 401)
    $r = Pedir GET '/api/v1/ping' -cab $auth
    Revisar "ping con token -> 200 labsetup-dashboard" ($r.Codigo -eq 200 -and $r.Texto -match 'labsetup-dashboard')

    $log1 = [Text.Encoding]::UTF8.GetBytes("Registro de prueba F2`r`nAcci$([char]0xF3)n con tilde: configuraci$([char]0xF3)n`r`n")
    $run1 = [guid]::NewGuid().ToString()
    $rep1 = Nuevo-Reporte 'SEDWSA01LC0105' 'F2' 1 $log1 $run1
    $r = Pedir POST '/api/v1/reportes' (Cuerpo-Api $rep1 $log1) -cab $auth
    Revisar "reporte nuevo -> 201" ($r.Codigo -eq 201)
    Revisar "mismo reporte sin token -> 401" ((Pedir POST '/api/v1/reportes' (Cuerpo-Api $rep1 $log1)).Codigo -eq 401)
    $r = Pedir POST '/api/v1/reportes' (Cuerpo-Api $rep1 $log1) -cab $auth
    Revisar "mismo reporte otra vez -> 200 ya existe" ($r.Codigo -eq 200 -and $r.Texto -match 'ya existe')
    $otro = Nuevo-Reporte 'SEDWSA01LC0105' 'F2' 1 $log1 $run1; $otro.errores = 5
    $r = Pedir POST '/api/v1/reportes' (Cuerpo-Api $otro $log1) -cab $auth
    Revisar "mismo runId + revision con otro contenido -> 409" ($r.Codigo -eq 409 -and $r.Texto -match 'otro contenido')
    $mal = Nuevo-Reporte 'SEDWSA01LC0106' 'F2' 1 $log1
    $r = Pedir POST '/api/v1/reportes' (Cuerpo-Api $mal ([Text.Encoding]::UTF8.GetBytes('otro log'))) -cab $auth
    Revisar "log que no coincide con su sha256 -> 422" ($r.Codigo -eq 422 -and $r.Texto -match 'no coincide')
    $mal.esquema = 'otra-cosa/9'
    Revisar "esquema desconocido -> 422" ((Pedir POST '/api/v1/reportes' (Cuerpo-Api $mal $log1) -cab $auth).Codigo -eq 422)
    Revisar "JSON roto -> 422" ((Pedir POST '/api/v1/reportes' '{"reporte": ' -cab $auth).Codigo -eq 422)
    $grande = New-Object byte[] (11MB)
    $r = Pedir POST '/api/v1/reportes' (Cuerpo-Api (Nuevo-Reporte 'SEDWSA01LC0107' 'F2' 1 $grande) $grande) -cab $auth
    Revisar "log de mas de 10 MB -> 413" ($r.Codigo -eq 413)

    # Revision 2 (Deep Freeze termino): se muestra la mas alta
    $log1b = [Text.Encoding]::UTF8.GetBytes("Registro de prueba F2`r`nAcci$([char]0xF3)n con tilde: configuraci$([char]0xF3)n`r`nDeep Freeze: ok`r`n")
    $rep1b = Nuevo-Reporte 'SEDWSA01LC0105' 'F2' 2 $log1b $run1; $rep1b.modulos.deepfreeze = 'ok'
    Revisar "revision 2 -> 201" ((Pedir POST '/api/v1/reportes' (Cuerpo-Api $rep1b $log1b) -cab $auth).Codigo -eq 201)
    # Otro PC de la sala: F1 lista, y uno con error
    $logF1 = [Text.Encoding]::UTF8.GetBytes("F1 de 02")
    Revisar "F1 de otro PC -> 201" ((Pedir POST '/api/v1/reportes' (Cuerpo-Api (Nuevo-Reporte 'SEDWSA01LC0102' 'F1' 1 $logF1) $logF1) -cab $auth).Codigo -eq 201)
    $logE = [Text.Encoding]::UTF8.GetBytes("F2 con error de 03")
    Revisar "F2 con error -> 201" ((Pedir POST '/api/v1/reportes' (Cuerpo-Api (Nuevo-Reporte 'SEDWSA01LC0103' 'F2' 1 $logE -resultado 'errores') $logE) -cab $auth).Codigo -eq 201)

    # ================================================================ paginas (con usuario y contrasena)
    Write-Host "`n== Paginas (usuario y contrasena) ==" -ForegroundColor Cyan
    $r = Pedir GET '/'
    Revisar "sin sesion -> redirige a /entrar" ($r.Codigo -in 302, 303, 307 -and $r.Lugar -eq '/entrar')
    Revisar "la API no pide sesion (solo token)" ((Pedir GET '/api/v1/ping' -cab $auth).Codigo -eq 200)
    $r = Pedir POST '/entrar' 'usuario=operador&clave=mala' 'application/x-www-form-urlencoded'
    Revisar "contrasena mala -> 401" ($r.Codigo -eq 401)
    $r = Pedir POST '/entrar' 'usuario=operador&clave=clave-de-prueba' 'application/x-www-form-urlencoded'
    Revisar "contrasena buena -> cookie de sesion" ($r.Codigo -in 302, 303 -and $r.Cookie -match '^labsetup_sesion=')
    $ses = @{ Cookie = ($r.Cookie -split ';')[0] }
    $r = Pedir GET '/' -cab $ses
    Revisar "avance: sala 101 en configuracion, con F1, F2 y error" ($r.Codigo -eq 200 -and $r.Texto -match 'Laboratorio 101' -and $r.Texto -match 'En configuraci' -and $r.Texto -match '0 de 30 verificados')
    $r = Pedir GET '/sala/101' -cab $ses
    Revisar "sala 101: 3 PCs, faltan equipos" ($r.Codigo -eq 200 -and $r.Texto -match 'SEDWSA01LC0102' -and $r.Texto -match 'SEDWSA01LC0103' -and $r.Texto -match 'Equipos sin datos')
    $r = Pedir GET '/equipo/SEDWSA01LC0105' -cab $ses
    Revisar "equipo: muestra la revision 2 de 2" ($r.Codigo -eq 200 -and $r.Texto -match 'Revisi.n:</span> 2 de 2' -and $r.Texto -match 'Deep Freeze|deepfreeze')
    $sha = Sha256 $log1b
    $r = Pedir GET "/log/$sha" -cab $ses
    Revisar "ver log (con tildes)" ($r.Codigo -eq 200 -and $r.Texto -match "configuraci$([char]0xF3)n")
    $r = Pedir GET "/log/$sha/descargar" -cab $ses
    Revisar "descargar log identico" ($r.Codigo -eq 200 -and (Sha256 $r.Bytes) -eq $sha)
    Revisar "equipo inexistente -> 404" ((Pedir GET '/equipo/NOEXISTE01' -cab $ses).Codigo -eq 404)
    $r = Pedir GET '/?f=error' -cab $ses
    Revisar "avance: lista de equipos con error" ($r.Texto -match '1 equipo con error' -and $r.Texto -match '/sala/101\?equipo=SEDWSA01LC0103')
    $r = Pedir GET '/fragmento/avance?q=0102' -cab $ses
    Revisar "buscar un equipo (fragmento htmx)" ($r.Texto -match '1 equipo encontrado' -and $r.Texto -match 'SEDWSA01LC0102' -and $r.Texto -notmatch '<html')
    $r = Pedir GET '/?q=%3Cscript%3E' -cab $ses
    Revisar "lo que se busca se muestra escapado" ($r.Codigo -eq 200 -and $r.Texto -notmatch '<script>[^<]*\u00BB')

    # ================================================================ distribucion de la sala
    Write-Host "`n== Distribucion de la sala ==" -ForegroundColor Cyan
    $dist = '{"filas":5,"izq":4,"der":3,"orden":"iv","vacios":["0-3"]}'
    $r = Pedir GET '/sala/101' -cab $ses
    Revisar "sin indicarla: el mapa va por numero, de izquierda a derecha" ($r.Texto -match 'data-guardada="false"' -and $r.Texto -match '&#34;orden&#34;:&#34;id&#34;')
    Revisar "guardar sin sesion no se puede" ((Pedir POST '/sala/101/distribucion' $dist).Codigo -in 302, 303, 307)
    Revisar "guardar con un formulario de otra pagina no se puede -> 415" ((Pedir POST '/sala/101/distribucion' 'filas=5' 'application/x-www-form-urlencoded' -cab $ses).Codigo -eq 415)
    $r = Pedir POST '/sala/101/distribucion' '{"filas":4,"izq":4,"der":3,"orden":"id"}' -cab $ses
    Revisar "si no caben los equipos -> 422 y lo explica" ($r.Codigo -eq 422 -and $r.Texto -match 'Faltan 2 puestos para los 30 equipos')
    Revisar "sala inexistente -> 404" ((Pedir POST '/sala/999/distribucion' $dist -cab $ses).Codigo -eq 404)
    Revisar "guardar -> 200" ((Pedir POST '/sala/101/distribucion' $dist -cab $ses).Codigo -eq 200)
    $r = Pedir GET '/fragmento/sala/101' -cab $ses
    Revisar "sin LABSETUP_ADMINS nadie abre el panel" ((Pedir GET '/admin/usuarios' -cab $ses).Codigo -eq 403)
    Revisar "queda guardada" ($r.Texto -match 'data-guardada="true"' -and $r.Texto -match '&#34;filas&#34;:5' -and $r.Texto -match '0-3')

    # ================================================================ subir registros
    Write-Host "`n== Subir registros ==" -ForegroundColor Cyan
    $logS = [Text.Encoding]::UTF8.GetBytes("Registro subido a mano de 08")
    $repS = Nuevo-Reporte 'SEDWSA01LC0108' 'F2' 1 $logS
    $jsonS = [Text.Encoding]::UTF8.GetBytes(($repS | ConvertTo-Json -Depth 8))
    $bom = [byte[]](0xEF, 0xBB, 0xBF) + $jsonS
    $mp = Multipart @(
        @{ Nombre = "logs/Sala101/instalacion/SEDWSA01LC0108_F2.log"; Bytes = $logS },
        @{ Nombre = "logs/reportes/$($repS.runId)_r1.json"; Bytes = $bom },
        @{ Nombre = "logs/reportes/enviados/${run1}_r1.json"; Bytes = [Text.Encoding]::UTF8.GetBytes(($rep1 | ConvertTo-Json -Depth 8)) },
        @{ Nombre = "logs/reportes/roto.json"; Bytes = [Text.Encoding]::UTF8.GetBytes('{ no es json') },
        @{ Nombre = "logs/Sala101/errores/suelto.log"; Bytes = [Text.Encoding]::UTF8.GetBytes('log sin reporte') },
        @{ Nombre = "logs/resumen.csv"; Bytes = [Text.Encoding]::UTF8.GetBytes('a;b') }
    )
    $r = Pedir POST '/subir' $mp.Bytes $mp.Tipo -cab $ses
    Revisar "subir sin sesion no se puede" ((Pedir POST '/subir' $mp.Bytes $mp.Tipo).Codigo -in 302, 303, 307)
    $t = $r.Texto
    Revisar "subir: 5 revisados, 2 nuevos (json + su log), 1 ya estaba, 1 sin reporte, 1 rechazado, 1 omitido" (
        $r.Codigo -eq 200 -and $t -match '5 archivo\(s\) revisados: 2 nuevo\(s\), 1 ya estaban, 1 sin reporte y 1 rechazado' -and $t -match 'Se omitieron 1')
    $mp2 = Multipart @(@{ Nombre = 'otra-vez.json'; Bytes = $jsonS }, @{ Nombre = 'otra-vez.log'; Bytes = $logS })
    $r = Pedir POST '/subir' $mp2.Bytes $mp2.Tipo -cab ($ses + @{ 'HX-Request' = 'true' })
    Revisar "subir lo mismo otra vez: sin duplicados (fragmento htmx)" ($r.Texto -match '0 nuevo\(s\), 2 ya estaban' -and $r.Texto -notmatch '<html')
    Revisar "el PC subido aparece con su log" ((Pedir GET "/log/$(Sha256 $logS)" -cab $ses).Codigo -eq 200)

    # ================================================================ exportar
    Write-Host "`n== Exportar ==" -ForegroundColor Cyan
    $r = Pedir GET '/exportar/equipos.csv?sala=101' -cab $ses
    Revisar "CSV de equipos: BOM, ';' y 4 PCs" ($r.Codigo -eq 200 -and $r.Bytes[0] -eq 0xEF -and $r.Texto -match 'Sala;Equipo;N' -and ([regex]::Matches($r.Texto, '(?m)^101;SEDWSA01LC01\d\d;')).Count -eq 4)
    $r = Pedir GET '/exportar/ejecuciones.csv' -cab $ses
    Revisar "CSV de ejecuciones: revision 2 y no la 1" ($r.Codigo -eq 200 -and $r.Texto -match "$run1" -and ([regex]::Matches($r.Texto, $run1)).Count -eq 1)
    $r = Pedir GET '/exportar/labsetup.xlsx' -cab $ses
    Revisar "Excel (.xlsx)" ($r.Codigo -eq 200 -and $r.Bytes[0] -eq 0x50 -and $r.Bytes[1] -eq 0x4B -and $r.Tipo -match 'spreadsheetml')
    Revisar "pagina Exportar" ((Pedir GET '/exportar' -cab $ses).Texto -match 'labsetup.xlsx\?sala=101')
    Detener-Contenedor $c1

    # ================================================================ API desactivada, sin usuario
    Write-Host "`n== Solo pendrive (API desactivada) ==" -ForegroundColor Cyan
    Iniciar-Contenedor $c1 @()
    $r = Pedir GET '/api/v1/ping' -cab $auth
    Revisar "ping -> 403 API desactivada" ($r.Codigo -eq 403 -and $r.Texto -match 'desactivada')
    Revisar "paginas sin contrasena" ((Pedir GET '/subir').Codigo -eq 200)
    Detener-Contenedor $c1

    # ================================================================ Cloudflare Access
    Write-Host "`n== Cloudflare Access ==" -ForegroundColor Cyan
    Iniciar-Contenedor $c1 @("LABSETUP_TOKEN=$token", 'LABSETUP_ACCESO=confiar')
    Revisar "confiar: sin cabecera de Access -> 403" ((Pedir GET '/').Codigo -eq 403)
    $cf = @{ 'Cf-Access-Jwt-Assertion' = 'x.y.z'; 'Cf-Access-Authenticated-User-Email' = 'ana@ejemplo.cl' }
    $r = Pedir GET '/' -cab $cf
    Revisar "confiar: con cabecera -> 200 y muestra el correo" ($r.Codigo -eq 200 -and $r.Texto -match 'ana@ejemplo.cl')
    Revisar "confiar: API con cabecera y token -> 200" ((Pedir GET '/api/v1/ping' -cab ($cf + $auth)).Codigo -eq 200)
    Revisar "/salud siempre responde" ((Pedir GET '/salud').Codigo -eq 200)
    Detener-Contenedor $c1

    # ================================================================ roles (con Access: cada persona es un correo)
    Write-Host "`n== Roles y panel de administracion ==" -ForegroundColor Cyan
    Iniciar-Contenedor $c1 @("LABSETUP_TOKEN=$token", 'LABSETUP_ACCESO=confiar', 'LABSETUP_ADMINS=Jefe@ejemplo.local')
    $como = { param($correo, [switch]$Hx) $h = @{ 'Cf-Access-Jwt-Assertion' = 'x.y.z'; 'Cf-Access-Authenticated-User-Email' = $correo }; if ($Hx) { $h['HX-Request'] = 'true' }; $h }
    $jefe = & $como 'jefe@ejemplo.local'; $jefeHx = & $como 'jefe@ejemplo.local' -Hx
    $ana = & $como 'ana@ejemplo.local'; $anaHx = & $como 'ana@ejemplo.local' -Hx
    $form = 'application/x-www-form-urlencoded'
    $r = Pedir GET '/' -cab $ana
    Revisar "operador: ve el dashboard, sin el panel en el menu" ($r.Codigo -eq 200 -and $r.Texto -notmatch 'href="/admin"')
    $cerradas = foreach ($x in '/admin', '/admin/usuarios', '/admin/historial') { (Pedir GET $x -cab $ana).Codigo }
    Revisar "operador: el panel responde 403" (@($cerradas | Where-Object { $_ -ne 403 }).Count -eq 0)
    $r = Pedir POST '/admin/usuarios/rol' 'correo=ana%40ejemplo.local&rol=admin' $form -cab $anaHx
    Revisar "operador: no puede hacerse administrador" ($r.Codigo -eq 403 -and (Pedir GET '/admin/usuarios' -cab $ana).Codigo -eq 403)
    $r = Pedir POST '/admin/usuarios/nombre' 'correo=ana%40ejemplo.local&nombre=Ana+Soto' $form -cab $jefeHx
    Revisar "nombre: lo pone el administrador y queda en el historial" ($r.Texto -match 'aparece como Ana Soto' -and (Pedir GET '/admin/historial' -cab $jefe).Texto -match 'Puso el nombre Ana Soto')
    Revisar "el nombre reemplaza al correo arriba a la derecha" ((Pedir GET '/' -cab $ana).Texto -match 'title="ana@ejemplo\.local">Ana Soto<')
    $r = Pedir POST '/admin/usuarios/agregar' 'correo=Beto%40ejemplo.local&nombre=Beto+Soto' $form -cab $jefeHx
    $r = Pedir POST '/admin/usuarios/nombre' 'correo=jefe%40ejemplo.local&nombre=Jefa+Soto' $form -cab $jefeHx
    Revisar "nombre propio: tambien cambia arriba a la derecha" ($r.Texto -match 'id="yo"[^>]*hx-swap-oob="true">Jefa Soto<')
    Revisar "agregar persona: queda con su nombre antes de entrar" ($r.Texto -match 'value="Beto Soto"' -and (Pedir GET '/' -cab (& $como 'beto@ejemplo.local')).Texto -match '>Beto Soto<')
    Revisar "agregar persona: repetida o con mal correo no" ((Pedir POST '/admin/usuarios/agregar' 'correo=beto%40ejemplo.local&nombre=X' $form -cab $jefeHx).Texto -match 'ya est' -and (Pedir POST '/admin/usuarios/agregar' 'correo=beto&nombre=X' $form -cab $jefeHx).Texto -match 'correo completo')
    Revisar "nombres: un operador no los cambia" ((Pedir POST '/admin/usuarios/nombre' 'correo=ana%40ejemplo.local&nombre=X' $form -cab $anaHx).Codigo -eq 403 -and (Pedir POST '/admin/usuarios/agregar' 'correo=x%40ejemplo.local&nombre=X' $form -cab $anaHx).Codigo -eq 403)
    Revisar "un token de servicio no entra al panel" ((Pedir GET '/admin/usuarios' -cab (& $como '')).Codigo -eq 403)
    $r = Pedir GET '/admin/usuarios' -cab $jefe
    Revisar "administrador fijo: ve los usuarios" ($r.Codigo -eq 200 -and $r.Texto -match 'ana@ejemplo.local' -and $r.Texto -match 'Fijado en el servidor')
    Revisar "sin LabSetup.exe: ni boton ni rutas" ((Pedir GET '/' -cab $jefe).Texto -notmatch 'LabSetup\.exe' -and (Pedir GET '/descargar/LabSetup.exe' -cab $jefe).Codigo -eq 404 -and (Pedir GET '/conectar' -cab $jefe).Codigo -eq 404)
    Revisar "administrador: tiene el panel en el menu" ((Pedir GET '/' -cab $jefe).Texto -match 'href="/admin"')
    Revisar "un cambio desde otra pagina web no se acepta" ((Pedir POST '/admin/usuarios/rol' 'correo=ana%40ejemplo.local&rol=admin' $form -cab $jefe).Codigo -eq 403)
    $r = Pedir POST '/admin/usuarios/bloqueo' 'correo=jefe%40ejemplo.local&bloquear=true' $form -cab $jefeHx
    Revisar "el administrador fijo no se puede bloquear" ($r.Texto -match 'LABSETUP_ADMINS' -and (Pedir GET '/admin/usuarios' -cab $jefe).Codigo -eq 200)
    $r = Pedir POST '/admin/usuarios/rol' 'correo=ana%40ejemplo.local&rol=admin' $form -cab $jefeHx
    Revisar "cambiar el rol: el nuevo administrador entra al panel" ($r.Codigo -eq 200 -and $r.Texto -match 'ahora es Administrador' -and (Pedir GET '/admin/usuarios' -cab $ana).Codigo -eq 200)
    $r = Pedir POST '/admin/usuarios/bloqueo' 'correo=ana%40ejemplo.local&bloquear=true' $form -cab $jefeHx
    $r2 = Pedir GET '/' -cab $ana
    Revisar "bloqueado: no ve nada y se le explica" ($r.Codigo -eq 200 -and $r2.Codigo -eq 403 -and $r2.Texto -match 'bloqueado' -and (Pedir GET '/exportar/equipos.csv' -cab $ana).Codigo -eq 403)
    Revisar "bloquear a una persona no corta la API de los PCs" ((Pedir GET '/api/v1/ping' -cab ($ana + $auth)).Codigo -eq 200)
    [void](Pedir POST '/admin/usuarios/bloqueo' 'correo=ana%40ejemplo.local&bloquear=false' $form -cab $jefeHx)
    Revisar "desbloqueado: vuelve a entrar" ((Pedir GET '/' -cab $ana).Codigo -eq 200)
    $r = Pedir POST '/admin/usuarios/rol' 'correo=ana%40ejemplo.local&rol=operador' $form -cab $anaHx
    Revisar "quien deja de ser administrador sale del panel" ($r.Codigo -eq 200 -and (Pedir GET '/admin/usuarios' -cab $ana).Codigo -eq 403)
    $r = Pedir GET '/admin/historial?seccion=Usuarios' -cab $jefe
    Revisar "historial: quien cambio que" ($r.Texto -match 'a Administrador a ana@ejemplo.local' -and $r.Texto -match 'Bloque. a ana@ejemplo.local' -and $r.Texto -match 'por primera vez, como Administrador')

    # ================================================================ equipos y alertas
    Write-Host "`n== Equipos y alertas ==" -ForegroundColor Cyan
    $enviar = { param($equipo, $serie, $texto) $l = [Text.Encoding]::UTF8.GetBytes($texto); $x = Nuevo-Reporte $equipo 'F2' 1 $l; $x.serie = $serie; $x.equipoAnterior = 'OTRO-NOMBRE'
        [void](Pedir POST '/api/v1/reportes' (Cuerpo-Api $x $l) -cab ($jefe + $auth)); $l }
    $l1 = & $enviar 'SEDWSA01LC0112' 'EJ112X7' 'registro uno'
    $l2 = & $enviar 'SEDWSA01LC0112' 'EJ731X9' 'registro dos'
    $l3 = & $enviar 'SEDWSA01LC0118' 'EJ118X7' 'registro tres'
    $r = Pedir GET '/admin/equipos' -cab $jefe
    Revisar "equipos: lista y alerta de nombre repetido" ($r.Codigo -eq 200 -and $r.Texto -match 'Dos PCs usan el nombre SEDWSA01LC0112' -and $r.Texto -match 'EJ118X7')
    Revisar "buscar por serie" ((Pedir GET '/admin/equipos?q=ej118' -cab $jefe).Texto -match 'Se muestran 1 de 1')
    $r = Pedir GET '/admin/trabajo?periodo=todo' -cab $jefe
    Revisar "trabajo: quien hizo cada equipo" ($r.Codigo -eq 200 -and $r.Texto -match '<strong>Ana P' -and $r.Texto -match '/equipo/SEDWSA01LC01')
    Revisar "trabajo: solo administradores" ((Pedir GET '/admin/trabajo' -cab $ana).Codigo -eq 403)
    $abiertas = foreach ($x in '/admin/equipos', '/admin/archivos', '/admin/archivos/zip?ids=0123456789abcdef') { (Pedir GET $x -cab $ana).Codigo }
    Revisar "operador: no entra a Equipos ni a Archivos" (@($abiertas | Where-Object { $_ -ne 403 }).Count -eq 0)
    $r = Pedir POST '/admin/equipos/descartar' 'clave=nombre%7CSEDWSA01LC0112%7CEJ112X7%7CEJ731X9' $form -cab $jefeHx
    Revisar "descartar una alerta" ($r.Codigo -eq 200 -and (Pedir GET '/admin/equipos' -cab $jefe).Texto -notmatch 'Dos PCs usan')
    $r = Pedir POST '/admin/equipos/ocultar' 'equipo=SEDWSA01LC0118&ocultar=true' $form -cab $jefeHx
    Revisar "ocultar: no cuenta en la sala ni en lo exportado" ($r.Codigo -eq 200 -and (Pedir GET '/sala/101' -cab $ana).Texto -notmatch 'data-clave="SEDWSA01LC0118"' -and (Pedir GET '/exportar/equipos.csv' -cab $ana).Texto -notmatch 'SEDWSA01LC0118' -and (Pedir GET '/equipo/SEDWSA01LC0118' -cab $ana).Codigo -eq 200)
    [void](Pedir POST '/admin/equipos/ocultar' 'equipo=SEDWSA01LC0118&ocultar=false' $form -cab $jefeHx)
    Revisar "volver a mostrar" ((Pedir GET '/sala/101' -cab $ana).Texto -match 'data-clave="SEDWSA01LC0118"')

    # ================================================================ archivos
    Write-Host "`n== Archivos ==" -ForegroundColor Cyan
    $i1 = (Sha256 $l1).Substring(0, 16); $i2 = (Sha256 $l2).Substring(0, 16); $i3 = (Sha256 $l3).Substring(0, 16)
    Revisar "archivos: los 3 registros" ((Pedir GET '/admin/archivos' -cab $jefe).Texto -match '3 registros, ')
    $r = Pedir GET "/admin/archivos/zip?ids=$i1,$i2" -cab $jefe
    Add-Type -AssemblyName System.IO.Compression
    $dentro = @((New-Object IO.Compression.ZipArchive((New-Object IO.MemoryStream(, $r.Bytes)), [IO.Compression.ZipArchiveMode]::Read)).Entries)
    Revisar "descargar dos en un .zip" ($r.Codigo -eq 200 -and $dentro.Count -eq 2 -and @($dentro | Where-Object { $_.FullName -like 'Laboratorio 101/*' }).Count -eq 2)
    Revisar "seleccion no valida -> 422" ((Pedir GET '/admin/archivos/zip?ids=..%2F..%2Fetc' -cab $jefe).Codigo -eq 422)
    Revisar "operador: no puede borrar" ((Pedir POST '/admin/archivos/borrar' "ids=$i1" $form -cab $anaHx).Codigo -eq 403 -and (Pedir GET "/log/$(Sha256 $l1)" -cab $ana).Codigo -eq 200)
    $r = Pedir POST '/admin/archivos/borrar' "ids=$i1" $form -cab $jefeHx
    Revisar "borrar uno: se va el registro y queda el reporte" ($r.Texto -match '2 registros, ' -and (Pedir GET "/log/$(Sha256 $l1)" -cab $ana).Codigo -eq 410 -and (Pedir GET "/log/$(Sha256 $l2)" -cab $ana).Codigo -eq 200 -and (Pedir GET '/equipo/SEDWSA01LC0112' -cab $ana).Codigo -eq 200)
    $r = Pedir POST '/admin/archivos/retencion' 'dias=90' $form -cab $jefeHx
    Revisar "cambiar el plazo: nada vencido, no borra" ($r.Texto -match 'se guardan 90 d' -and $r.Texto -match '2 registros, ')
    Revisar "un plazo inventado -> 422" ((Pedir POST '/admin/archivos/retencion' 'dias=1' $form -cab $jefeHx).Codigo -eq 422)
    $r = Pedir GET '/admin/historial' -cab $jefe
    Revisar "historial: ocultar, descartar, borrar y plazo" ($r.Texto -match 'Ocult. SEDWSA01LC0118' -and $r.Texto -match 'Descart. la alerta' -and $r.Texto -match 'Borr. el registro' -and $r.Texto -match 'se guardan los registros: 90')

    # ================================================================ salas y rondas
    Write-Host "`n== Salas y rondas ==" -ForegroundColor Cyan
    $json = 'application/json'
    $sala102 = '"sede":"SE","ambito":"D","tipo":"WS","torre":"A","piso":"01","uso":"LC","codigo":"02","nombre":"Laboratorio 102","digitos":"2","cantidad":"20","profesor":true,"numero_profesor":"00","red":"wifi","ssid":"LAB_WIFI","dominio":"si","fqdn":"ejemplo.local","netbios":"EJEMPLO","alumno":"EJEMPLO\\lab-alumno"'
    $r = Pedir POST '/configurar/salas/revisar' "{`"paso`":-1,$sala102}" $json -cab $anaHx
    Revisar "asistente: vista previa de los nombres" ($r.Codigo -eq 200 -and $r.Texto -match 'SEDWSA01LC0201' -and $r.Texto -match 'SEDWSA01LC0220' -and $r.Texto -match 'SEDWSA01LC0200')
    $r = Pedir POST '/configurar/salas/revisar' "{`"paso`":0,$($sala102 -replace '"uso":"LC"', '"uso":"LCXYZ"')}" $json -cab $anaHx
    Revisar "asistente: un nombre muy largo se explica en su paso" ($r.Texto -match '17 letras' -and $r.Texto -match '"paso":0')
    $r = Pedir POST '/configurar/salas/guardar' "{$sala102}" $json -cab $anaHx
    Revisar "un operador crea una sala: aparece en 0% y sin empezar" ($r.Texto -match '"id":"102"' -and (Pedir GET '/' -cab $ana).Texto -match 'Laboratorio 102' -and (Pedir GET '/sala/102' -cab $ana).Texto -match '0 de 20 verificados')
    Revisar "se puede editar su distribucion antes de empezar" ((Pedir POST '/sala/102/distribucion' '{"filas":4,"izq":5,"der":0,"orden":"id"}' -cab $ana).Codigo -eq 200)
    Revisar "sala repetida: avisa" ((Pedir POST '/configurar/salas/guardar' "{$sala102}" $json -cab $anaHx).Texto -match 'Ya existe la sala 102')
    Revisar "nombres que se confunden: avisa" ((Pedir POST '/configurar/salas/guardar' "{$sala102,`"id`":`"109`"}" $json -cab $anaHx).Texto -match 'casi igual')
    $r = Pedir GET '/configurar/salas' -cab $ana
    Revisar "la sala dice que le falta" ($r.Texto -match 'Falta la contrase.a del Wi-Fi LAB_WIFI' -and $r.Texto -match 'se pedir. en cada PC')
    $r = Pedir POST '/configurar/salas/guardar' "{$($sala102 -replace '"cantidad":"20"', '"cantidad":"18"'),`"original`":`"102`"}" $json -cab $anaHx
    Revisar "editarla: cambia la cantidad de equipos" ($r.Texto -match '"id":"102"' -and (Pedir GET '/sala/102' -cab $ana).Texto -match '0 de 18 verificados' -and (Pedir GET '/configurar/sala/102' -cab $ana).Texto -match 'value="18"')
    $cerradas = @((Pedir GET '/configurar/salas' -cab (& $como '')).Codigo, (Pedir POST '/configurar/salas/guardar' "{$sala102}" $json -cab (& $como '' -Hx)).Codigo, (Pedir POST '/configurar/salas/guardar' "{$sala102}" $json -cab $ana).Codigo)
    Revisar "sin una cuenta (token de servicio) o desde otra pagina no se configura" (@($cerradas | Where-Object { $_ -ne 403 }).Count -eq 0)
    $cerradas = @((Pedir GET '/admin/salas' -cab $ana).Codigo, (Pedir GET '/admin/respaldo' -cab $ana).Codigo, (Pedir POST '/admin/salas/ronda' 'id=101' $form -cab $anaHx).Codigo)
    Revisar "operador: no entra a Salas ni descarga el respaldo" (@($cerradas | Where-Object { $_ -ne 403 }).Count -eq 0)
    Start-Sleep -Milliseconds 1200
    $r = Pedir POST '/admin/salas/ronda' 'id=101' $form -cab $jefeHx
    $ronda = [regex]::Match($r.Texto, 'name="ronda" value="(\d+)"').Groups[1].Value
    $s = (Pedir GET '/sala/101' -cab $ana).Texto
    Revisar "ronda nueva: la sala vuelve a cero" ($ronda -and $s -match 'Sin empezar' -and $s -notmatch 'data-clave="SEDWSA01LC0112"')
    Revisar "ronda nueva: no se pierde nada" ((Pedir GET '/equipo/SEDWSA01LC0112' -cab $ana).Codigo -eq 200 -and (Pedir GET '/exportar/ejecuciones.csv' -cab $ana).Texto -match 'SEDWSA01LC0112' -and (Pedir GET '/admin/equipos' -cab $jefe).Texto -match 'Ronda anterior')
    [void](& $enviar 'SEDWSA01LC0118' 'EJ118X7' 'ya en la ronda nueva')
    $s = (Pedir GET '/sala/101' -cab $ana).Texto
    Revisar "un reporte nuevo cuenta en la ronda nueva" ($s -match 'data-clave="SEDWSA01LC0118"' -and $s -notmatch 'data-clave="SEDWSA01LC0112"')
    [void](Pedir POST '/admin/salas/deshacer' "ronda=$ronda" $form -cab $jefeHx)
    Revisar "deshacer la ronda" ((Pedir GET '/sala/101' -cab $ana).Texto -match 'data-clave="SEDWSA01LC0112"')
    [void](Pedir POST '/configurar/salas/eliminar' 'id=102' $form -cab $anaHx)
    Revisar "eliminar la sala; una con reportes no se quita del inicio" ((Pedir GET '/' -cab $ana).Texto -notmatch 'Laboratorio 102' -and (Pedir POST '/admin/salas/quitar' 'id=101' $form -cab $jefeHx).Texto -match 'no se puede quitar')

    # ================================================================ respaldo: descargarlo y restaurarlo en otro contenedor
    Write-Host "`n== Respaldo ==" -ForegroundColor Cyan
    $r = Pedir GET '/admin/respaldo' -cab $jefe
    $zip = New-Object IO.Compression.ZipArchive((New-Object IO.MemoryStream(, $r.Bytes)), [IO.Compression.ZipArchiveMode]::Read)
    $dentro = @($zip.Entries | ForEach-Object { $_.FullName })
    Revisar "respaldo: base, registros e instrucciones" ($r.Codigo -eq 200 -and $dentro -contains 'labsetup.db' -and $dentro -contains 'LEEME.txt' -and @($dentro | Where-Object { $_ -like 'logs/*.log' }).Count -eq 3)
    Detener-Contenedor $c1
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "labsetup-respaldo-$([guid]::NewGuid().ToString('N'))"
    $c2 = 'labsetup-prueba-restaurado'
    try {
        foreach ($e in $zip.Entries) {
            $destino = Join-Path $tmp $e.FullName
            [void](New-Item -ItemType Directory -Force (Split-Path $destino -Parent))
            $de = $e.Open(); $a = [IO.File]::Create($destino); $de.CopyTo($a); $a.Dispose(); $de.Dispose()
        }
        docker rm -f -v $c2 2>$null | Out-Null
        docker create --name $c2 -p "127.0.0.1:${Puerto}:8080" -e LABSETUP_ACCESO=confiar -e LABSETUP_ADMINS=jefe@ejemplo.local $Imagen | Out-Null
        docker cp "$tmp/." "${c2}:/datos" | Out-Null
        docker run --rm --user root --volumes-from $c2 --entrypoint chown $Imagen -R labsetup /datos
        docker start $c2 | Out-Null
        for ($i = 0; $i -lt 40; $i++) { try { if ((Pedir GET '/salud').Codigo -eq 200) { break } } catch {}; Start-Sleep -Milliseconds 500 }
        $s = Pedir GET '/sala/101' -cab $ana
        $h = Pedir GET '/admin/historial' -cab $jefe
        Revisar "restaurado en otro contenedor: las salas" ($s.Texto -match 'data-clave="SEDWSA01LC0112"')
        Revisar "restaurado: los registros" ((Pedir GET "/log/$(Sha256 $l2)" -cab $ana).Codigo -eq 200)
        Revisar "restaurado: el historial y los usuarios" ($h.Texto -match 'Cre. la sala Laboratorio 102, 20 equipos' -and (Pedir GET '/admin/usuarios' -cab $jefe).Texto -match 'ana@ejemplo.local')
    } finally {
        Detener-Contenedor $c2
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Detener-Contenedor $c1

    # ================================================================ kit base: claves y archivos cifrados
    Write-Host "`n== Kit base ==" -ForegroundColor Cyan
    $entorno = @('LABSETUP_ACCESO=confiar', 'LABSETUP_ADMINS=jefe@ejemplo.local')
    Iniciar-Contenedor $c1 $entorno
    $r = Pedir GET '/admin/kit' -cab $jefe
    Revisar "sin LABSETUP_LLAVE: lo explica, y lo demas funciona" ($r.Codigo -eq 200 -and $r.Texto -match 'desactivado' -and $r.Texto -match 'LABSETUP_LLAVE' -and $r.Texto -notmatch 'data-pieza' -and (Pedir GET '/' -cab $ana).Codigo -eq 200)
    Revisar "sin LABSETUP_LLAVE: no guarda claves ni archivos" ((Pedir POST '/admin/kit/clave' 'tipo=red&nombre=X&clave=12345678' $form -cab $jefeHx).Codigo -eq 503 -and (Pedir POST '/subidas' '{"ruta":"programas/a/a.msi","bytes":1,"huella":"1"}' -cab $jefeHx).Codigo -eq 503)
    Detener-Contenedor $c1

    $llave = 'llave-de-prueba-0123456789abcdef0123456789'
    Iniciar-Contenedor $c1 ($entorno + "LABSETUP_LLAVE=$llave")
    [void](Pedir GET '/' -cab $ana)
    $cerradas = @((Pedir GET '/admin/kit' -cab $ana).Codigo, (Pedir POST '/admin/kit/clave' 'tipo=red&nombre=X&clave=12345678' $form -cab $anaHx).Codigo, (Pedir POST '/subidas' '{"ruta":"programas/netsupport/Setup.exe","bytes":1,"huella":"1"}' -cab $anaHx).Codigo, (Pedir GET '/admin/kit/archivo?ruta=programas%2Fnetsupport%2FSetup.exe' -cab $ana).Codigo)
    Revisar "operador: no entra al kit base ni sube sus archivos" (@($cerradas | Where-Object { $_ -ne 403 }).Count -eq 0)
    Revisar "kit vacio: dice que falta" ((Pedir GET '/admin/kit' -cab $jefe).Texto -match 'Falta para completarlo' )

    # Claves: cada una con un texto que se pueda buscar despues
    $formularios = @(
        'tipo=red&nombre=LAB_WIFI&clave=OCULTO-wifi',
        'tipo=cuenta&nombre=EJEMPLO%5Clab-alumno&clave=OCULTO-alumno',
        'tipo=cuenta&nombre=EJEMPLO%5Clab-docente&clave=',
        'tipo=office&grupo=office-2024&nombre=ProPlus+2024&clave=XXXXX-XXXXX-XXXXX-XXXXX-XXXXX',
        'tipo=licencia&licenciatario=OCULTO-quien&serie=OCULTO-serie&max=100&codigo=OCULTO-codigo',
        'tipo=acceso&cliente=OCULTO0123.access&secreto=OCULTO0123456789012345678901234567')
    $respuestas = @($formularios | ForEach-Object { Pedir POST '/admin/kit/clave' $_ $form -cab $jefeHx })
    Revisar "guardar las claves" (@($respuestas | Where-Object { $_.Codigo -ne 200 -or $_.Texto -notmatch 'Se guard. la' }).Count -eq 0)
    $r = Pedir POST '/admin/kit/clave' 'tipo=red&nombre=OTRA_RED&clave=OCULTO+' $form -cab $jefeHx
    Revisar "clave mal escrita: lo explica, sin devolverla" ($r.Texto -match 'Escr.bela de nuevo' -and $r.Texto -match 'value="OTRA_RED"' -and $r.Texto -cnotmatch 'OCULTO')
    $r = Pedir POST '/admin/kit/clave' 'tipo=red&nombre=LAB_WIFI&clave=OCULTO-wifi-2' $form -cab $jefeHx
    Revisar "reemplazar una clave" ($r.Texto -match 'Se reemplaz. la clave de la red LAB_WIFI')
    Revisar "la cuenta sin clave se pide en cada PC" ($r.Texto -match 'se pide en cada PC')
    Revisar "codigos de nomenclatura" ((Pedir POST '/admin/kit/codigo' 'lista=usos&codigo=lc&nombre=Laboratorio+de+ejemplo' $form -cab $jefeHx).Texto -match 'Se guard. LC, Laboratorio de ejemplo')

    # Archivos: se cortan, el servidor se reinicia, y se sigue
    $rnd = New-Object Random 7
    $exe = New-Object byte[] (35MB + 123); $rnd.NextBytes($exe); $exe[0] = 0x4D; $exe[1] = 0x5A
    $shaExe = Sha256 $exe
    $trozo = 16MB
    $parte = { param($n) $l = [Math]::Min($trozo, $exe.Length - $n * $trozo); $b = New-Object byte[] $l; [Array]::Copy($exe, $n * $trozo, $b, 0, $l); , $b }
    $inicio = '{"ruta":"programas/netsupport/Setup.exe","bytes":' + $exe.Length + ',"huella":"1700000000000"}'
    $s = (Pedir POST '/subidas' $inicio -cab $jefeHx).Texto | ConvertFrom-Json
    $r = Pedir PUT "/subidas/$($s.id)/0" (& $parte 0) 'application/octet-stream' -cab $jefeHx
    Revisar "primer trozo recibido" ($r.Codigo -eq 200 -and $r.Texto -match '"recibidos":1')
    Revisar "no se puede saltar un trozo -> 409" ((Pedir PUT "/subidas/$($s.id)/2" (& $parte 2) 'application/octet-stream' -cab $jefeHx).Codigo -eq 409)
    Revisar "un trozo incompleto -> 422" ((Pedir PUT "/subidas/$($s.id)/1" ([byte[]](1, 2, 3)) 'application/octet-stream' -cab $jefeHx).Codigo -eq 422)
    Revisar "terminar antes de tiempo -> 409" ((Pedir POST "/subidas/$($s.id)/terminar" "{`"sha256`":`"$shaExe`"}" -cab $jefeHx).Codigo -eq 409)
    Revisar "desde otra pagina web no se acepta" ((Pedir POST '/subidas' $inicio -cab $jefe).Codigo -eq 403)
    docker restart -t 2 $c1 | Out-Null
    for ($i = 0; $i -lt 60; $i++) { try { if ((Pedir GET '/salud').Codigo -eq 200) { break } } catch {}; Start-Sleep -Milliseconds 250 }
    Revisar "tras el corte: la pagina ofrece seguir" ((Pedir GET '/admin/kit' -cab $jefe).Texto -match 'Qued. a medias \(33 %\)')
    $s2 = (Pedir POST '/subidas' $inicio -cab $jefeHx).Texto | ConvertFrom-Json
    Revisar "tras el corte: sigue donde quedo" ($s2.id -eq $s.id -and $s2.recibidos -eq 1)
    foreach ($n in 1, 2) { $r = Pedir PUT "/subidas/$($s.id)/$n" (& $parte $n) 'application/octet-stream' -cab $jefeHx }
    Revisar "terminar: se comprueba y queda guardado" ($r.Texto -match '"recibidos":3' -and (Pedir POST "/subidas/$($s.id)/terminar" "{`"sha256`":`"$shaExe`"}" -cab $jefeHx).Codigo -eq 200)
    Revisar "terminar otra vez no molesta" ((Pedir POST "/subidas/$($s.id)/terminar" "{`"sha256`":`"$shaExe`"}" -cab $jefeHx).Codigo -eq 200)
    $r = Pedir GET '/admin/kit/archivo?ruta=programas%2Fnetsupport%2FSetup.exe' -cab $jefe
    Revisar "se descarga identico" ($r.Codigo -eq 200 -and (Sha256 $r.Bytes) -eq $shaExe)
    $autologon = '{"ruta":"programas/autologon/Autologon64.exe","bytes":4,"huella":"1"}'
    $s = (Pedir POST '/subidas' $autologon -cab $jefeHx).Texto | ConvertFrom-Json
    Revisar "algo que no es un .exe no se acepta" ((Pedir PUT "/subidas/$($s.id)/0" 'hola' 'application/octet-stream' -cab $jefeHx).Codigo -eq 422)
    $s = (Pedir POST '/subidas' $autologon -cab $jefeHx).Texto | ConvertFrom-Json
    [void](Pedir PUT "/subidas/$($s.id)/0" 'MZ12' 'application/octet-stream' -cab $jefeHx)
    $r = Pedir POST "/subidas/$($s.id)/terminar" "{`"sha256`":`"$shaExe`"}" -cab $jefeHx
    Revisar "si llega distinto al original no se guarda" ($r.Codigo -eq 422 -and $r.Texto -match 'distinto' -and (Pedir GET '/admin/kit/archivo?ruta=programas%2Fautologon%2FAutologon64.exe' -cab $jefe).Codigo -eq 404)
    $r = Pedir POST '/subidas' '{"ruta":"programas/a/a.msi","bytes":99999999999,"huella":"1"}' -cab $jefeHx
    Revisar "lo que no cabe se avisa antes de subirlo" ($r.Codigo -in 507, 200)  # 200 solo si de verdad hay 100 GB libres
    if ($r.Codigo -eq 200) { [void](Pedir DELETE "/subidas/$(($r.Texto | ConvertFrom-Json).id)" -cab $jefeHx) }
    $malas = foreach ($x in 'config/secretos.json', 'programas/../motor/x.ps1', 'motor/modulos/x.ps1') { (Pedir POST '/subidas' "{`"ruta`":`"$x`",`"bytes`":1,`"huella`":`"1`"}" -cab $jefeHx).Codigo }
    Revisar "fuera de su carpeta no se guarda nada" (@($malas | Where-Object { $_ -ne 422 }).Count -eq 0)

    # Programas y salas: los sube y configura un operador
    $utf16 = [Text.Encoding]::Unicode
    $visor = [byte[]](@(0x4D, 0x5A) + @(0) * 10) + $utf16.GetBytes("ProductName`0") + [byte[]](0, 0) + $utf16.GetBytes("Visor de ejemplo`0") + [Text.Encoding]::ASCII.GetBytes('Inno Setup Setup Data')
    $subir = { param($ruta, [byte[]]$datos, $cab)
        $i = Pedir POST '/subidas' "{`"ruta`":`"$ruta`",`"bytes`":$($datos.Length),`"huella`":`"$(Sha256 $datos)`"}" -cab $cab
        if ($i.Codigo -ne 200) { return $i.Codigo }
        $i = $i.Texto | ConvertFrom-Json
        if ($i.lista) { return 'ya estaba' }
        [void](Pedir PUT "/subidas/$($i.id)/0" $datos 'application/octet-stream' -cab $cab)
        (Pedir POST "/subidas/$($i.id)/terminar" "{`"sha256`":`"$(Sha256 $datos)`"}" -cab $cab).Codigo }
    $idp = ((Pedir POST '/configurar/programas/preparar' '{"nombre":"visor-3.1-setup.exe"}' -cab $anaHx).Texto | ConvertFrom-Json).id
    Revisar "programa: un operador sube el instalador" ($idp -eq 'visor' -and (& $subir "programas/$idp/visor.exe" $visor $anaHx) -eq 200)
    Revisar "lo que ya llego no se sube de nuevo" ((& $subir "programas/$idp/visor.exe" $visor $anaHx) -eq 'ya estaba')
    $r = Pedir POST '/configurar/programas/crear' '{"id":"visor","instalador":"visor.exe","nombre":"visor-3.1-setup.exe","archivos":["visor.exe"]}' -cab $anaHx
    $r = Pedir GET '/configurar/programa/visor' -cab $ana
    Revisar "programa: detecta su nombre y como instalarlo solo" ($r.Texto -match 'value="Visor de ejemplo"' -and $r.Texto -match '/VERYSILENT')
    Revisar "sin sus archivos no se crea" ((Pedir POST '/configurar/programas/crear' '{"id":"otro","instalador":"otro.exe","nombre":"otro.exe","archivos":["otro.exe"]}' -cab $anaHx).Codigo -eq 422)
    $malas = @((& $subir 'programas/netsupport/Setup.exe' $visor $anaHx), (& $subir 'programas/autologon/x.exe' $visor $anaHx), (& $subir 'programas/visor/visor.exe' $visor (& $como '' -Hx)))
    Revisar "un operador no toca el kit base, y sin cuenta no se sube nada" (@($malas | Where-Object { $_ -ne 403 }).Count -eq 0)
    Revisar "sala.json y programa.json no se pueden subir" ((& $subir 'salas/Sala101/sala.json' $visor $anaHx) -eq 422 -and (& $subir 'programas/visor/programa.json' $visor $anaHx) -eq 422)
    $sala101 = '"sede":"SE","ambito":"D","tipo":"WS","torre":"A","piso":"01","uso":"LC","codigo":"01","nombre":"Laboratorio 101","digitos":"2","cantidad":"30","red":"wifi","ssid":"LAB_WIFI","dominio":"no","office":true,"conjunto":"office-2024","deepfreeze":true,"instalador":"DF.exe","programas":[{"id":"visor","aplicaA":"alumnos"}]'
    [void](Pedir POST '/configurar/salas/guardar' "{$sala101}" $json -cab $anaHx)
    $r = Pedir POST '/admin/kit/deepfreeze' 'politica=PoliticaEjemplo&grupos=INFORMATICA%0AREDES&patron=LAB+%7Bsala%7D&contacto=Ana+Soto' $form -cab $jefeHx
    Revisar "Deep Freeze Cloud: un administrador guarda sus datos" ($r.Codigo -eq 200 -and $r.Texto -match 'Se guardaron los datos de Deep Freeze Cloud' -and (Pedir POST '/admin/kit/deepfreeze' 'politica=X&grupos=&patron=&contacto=' $form -cab $anaHx).Codigo -eq 403)
    $r = Pedir POST '/configurar/salas/revisar' "{`"paso`":-1,`"deepfreeze`":true,`"grupo_padre`":`"REDES`",$sala102}" $json -cab $anaHx
    Revisar "Deep Freeze: que pedirle al administrador de la consola" ($r.Texto -match 'para la sala 102' -and $r.Texto -match 'LAB 102' -and $r.Texto -match 'Parent Group\): REDES' -and $r.Texto -match 'PoliticaEjemplo')
    $r = Pedir GET '/configurar/salas/nueva' -cab $ana
    Revisar "el asistente dice a quien pedirlo" ($r.Texto -match 'P.deselo a un administrador de Deep Freeze Cloud' -and $r.Texto -match 'Ana Soto' -and $r.Texto -match '<option>INFORMATICA</option>')
    $antes = (Pedir GET '/configurar/salas' -cab $ana).Texto
    [void](& $subir 'salas/Sala101/archivos/deepfreeze/DF.exe' $visor $anaHx)
    $r = Pedir GET '/configurar/salas' -cab $ana
    Revisar "sala: le falta su Deep Freeze hasta que se sube, y queda lista" ($antes -match 'Falta el instalador de Deep Freeze' -and $r.Texto -match '>Lista<' -and $r.Texto -notmatch 'class="faltas')
    $r = Pedir POST '/configurar/programa/visor/eliminar' 'x=1' $form -cab $anaHx
    Revisar "un programa en uso no se elimina" ($r.Texto -match 'lo usa Laboratorio 101' -and (Pedir GET '/configurar/programa/visor' -cab $ana).Codigo -eq 200)

    # Nada de lo secreto a la vista
    $vistas = @('/configurar/salas', '/configurar/sala/101', '/configurar/salas/nueva', '/configurar/programa/visor', '/admin/kit', '/admin/historial', '/admin/archivos', '/', '/exportar/equipos.csv') | ForEach-Object { (Pedir GET $_ -cab $jefe).Texto }
    $ErrorActionPreference = 'Continue'; $registro = docker logs $c1 2>&1 | Out-String; $ErrorActionPreference = 'Stop'
    $todo = (@($vistas) + @($respuestas | ForEach-Object { $_.Texto }) + $registro) -join "`n"
    Revisar "las claves no salen en paginas, historial ni registros" ($todo -cnotmatch 'OCULTO' -and $todo -notmatch [regex]::Escape($llave) -and $todo -match 'Guard. la clave de la red LAB_WIFI')

    # Respaldo: con la llave, sin ella y con otra
    $leerZip = { param($bytes) New-Object IO.Compression.ZipArchive((New-Object IO.MemoryStream(, $bytes)), [IO.Compression.ZipArchiveMode]::Read) }
    $sin = & $leerZip (Pedir GET '/admin/respaldo' -cab $jefe).Bytes
    $con = & $leerZip (Pedir GET '/admin/respaldo?instaladores=1' -cab $jefe).Bytes
    Revisar "respaldo: los instaladores van solo si se piden" (@($sin.Entries | Where-Object { $_.FullName -like 'archivos/*' }).Count -eq 0 -and @($con.Entries | Where-Object { $_.FullName -like 'archivos/*' }).Count -eq 3)
    Detener-Contenedor $c1
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "labsetup-kit-$([guid]::NewGuid().ToString('N'))"
    try {
        $latin = [Text.Encoding]::GetEncoding(28591)
        $legible = $false
        foreach ($e in $con.Entries) {
            $destino = Join-Path $tmp $e.FullName
            [void](New-Item -ItemType Directory -Force (Split-Path $destino -Parent))
            $de = $e.Open(); $a = [IO.File]::Create($destino); $de.CopyTo($a); $a.Dispose(); $de.Dispose()
            $t = $latin.GetString([IO.File]::ReadAllBytes($destino))
            if ($t.Contains('OCULTO') -or $t.Contains($llave)) { $legible = $true }
        }
        Revisar "respaldo: ni las claves ni la llave van legibles" (-not $legible)
        $restaurar = { param([string[]]$entorno, [string]$quitar)
            docker rm -f -v $c1 2>$null | Out-Null
            $x = @('create', '--name', $c1, '-p', "127.0.0.1:${Puerto}:8080"); foreach ($e in $entorno) { $x += @('-e', $e) }
            docker @x $Imagen | Out-Null
            docker cp "$tmp/." "${c1}:/datos" | Out-Null
            docker run --rm --user root --volumes-from $c1 --entrypoint sh $Imagen -c "rm -rf $quitar; chown -R labsetup /datos"
            docker start $c1 | Out-Null
            for ($i = 0; $i -lt 60; $i++) { try { if ((Pedir GET '/salud').Codigo -eq 200) { break } } catch {}; Start-Sleep -Milliseconds 250 } }
        & $restaurar ($entorno + "LABSETUP_LLAVE=$llave") '/datos/nada'
        $r = Pedir GET '/admin/kit/archivo?ruta=programas%2Fnetsupport%2FSetup.exe' -cab $jefe
        Revisar "restaurado con su llave: claves e instaladores" ((Sha256 $r.Bytes) -eq $shaExe -and (Pedir GET '/admin/kit' -cab $jefe).Texto -match 'data-reemplazar="LAB_WIFI"')
        & $restaurar ($entorno + "LABSETUP_LLAVE=$llave") '/datos/archivos'
        Revisar "restaurado sin los instaladores: pide subirlos de nuevo" ((Pedir GET '/admin/kit' -cab $jefe).Texto -match 'S.belo de nuevo')
        & $restaurar $entorno '/datos/nada'
        Revisar "restaurado sin llave: se ven las salas y el kit queda desactivado" ((Pedir GET '/' -cab $ana).Codigo -eq 200 -and (Pedir GET '/admin/kit' -cab $jefe).Texto -match 'desactivado')
        & $restaurar ($entorno + 'LABSETUP_LLAVE=otra-llave-0123456789abcdef0123456789ab') '/datos/nada'
        $r = Pedir GET '/admin/kit' -cab $jefe
        Revisar "restaurado con otra llave: lo dice y no la acepta" ($r.Texto -match 'no es la misma de antes' -and $r.Texto -notmatch 'data-pieza' -and (Pedir GET '/admin/kit/archivo?ruta=programas%2Fnetsupport%2FSetup.exe' -cab $jefe).Codigo -eq 503)
        $r = Pedir POST '/admin/kit/empezar' 'si=1' $form -cab $jefeHx
        Revisar "llave perdida: empezar de nuevo" ($r.Texto -match 'Falta para completarlo' -and $r.Texto -notmatch 'data-reemplazar="LAB_WIFI"' -and (Pedir POST '/admin/kit/clave' 'tipo=red&nombre=NUEVA&clave=12345678' $form -cab $jefeHx).Texto -match 'Se guard. la clave de la red NUEVA')
        Revisar "empezar de nuevo no sirve con la llave buena" ((Pedir POST '/admin/kit/empezar' 'si=1' $form -cab $jefeHx).Codigo -eq 409)
    } finally { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
    Detener-Contenedor $c1

    # ================================================================ importar y preparar un pendrive
    Write-Host "`n== Importar y preparar un pendrive ==" -ForegroundColor Cyan
    Iniciar-Contenedor $c1 ($entorno + "LABSETUP_LLAVE=$llave" + "LABSETUP_TOKEN=$token")
    [void](Pedir GET '/' -cab $ana)
    $ej = Join-Path $Repo 'ejemplos/LabSetup'
    $leer = { param($f) [IO.File]::ReadAllText((Join-Path $ej $f)) }
    $sec = (& $leer 'config/secretos.ejemplo.json') | ConvertFrom-Json
    # Claves de relleno, armadas aqui para que verificar-publico no las confunda con claves reales
    $sec.office.'office-2024'[0].clave = @('A' * 5) * 5 -join '-'; $sec.office.'office-2024'[1].clave = @('B' * 5) * 5 -join '-'
    $sec.cuentas.'EJEMPLO\lab-docente' = 'clave-de-lab-docente'
    $sec.redes | Add-Member OTRA_RED 'clave-de-otra-red'
    $sec.dashboard.cfAccessClientId = 'id-de-prueba.access'; $sec.dashboard.cfAccessClientSecret = 'secreto0123456789012345'
    $mz = [byte[]](@(0x4D, 0x5A) + @(7) * 5000)
    $ini = [Text.Encoding]::ASCII.GetBytes("0x00000000`r`nRoomSpec=LAB101`r`n")
    foreach ($x in 'programas/netsupport/Setup.exe', 'programas/netsupport/CKSINI.exe', 'programas/netsupport/plantilla-client32u.ini', 'programas/autologon/Autologon64.exe', 'programas/7zip/7z2408-x64.exe') { [void](& $subir $x $mz $jefeHx) }
    $deLa101 = 'salas/Sala101/archivos/netsupport/client32u.ini', 'salas/Sala101/archivos/netsupport/client32.ini'
    foreach ($x in $deLa101) { [void](& $subir $x $ini $jefeHx) }
    $cuerpo = '{"secretos":' + ($sec | ConvertTo-Json -Depth 8 -Compress) + ',"nomenclatura":' + (& $leer 'config/nomenclatura.json') +
        ',"programas":[{"datos":' + (& $leer 'programas/7zip/programa.json') + ',"archivos":["programas/7zip/7z2408-x64.exe"]}],"salas":[{"datos":' +
        (& $leer 'salas/Sala101/sala.json') + ',"archivos":["' + ($deLa101 -join '","') + '"]},{"datos":' + (& $leer 'salas/Sala102/sala.json') + ',"archivos":[]}]}'
    Revisar "importar es solo de administradores" ((Pedir POST '/admin/importar' $cuerpo -cab $anaHx).Codigo -eq 403 -and (Pedir GET '/admin/importar' -cab $ana).Codigo -eq 403)
    $r = Pedir POST '/admin/importar' $cuerpo -cab $jefeHx
    Revisar "importar: claves, codigos, programa y salas" ($r.Codigo -eq 200 -and $r.Texto -match '"mal":\[\]' -and $r.Texto -match 'Laboratorio 101' -and $r.Texto -match '7-Zip')
    Revisar "lo importado no devuelve ninguna clave" ($r.Texto -notmatch 'clave-de' -and (Pedir GET '/admin/kit' -cab $jefe).Texto -notmatch 'clave-de-')
    $r = Pedir POST '/configurar/pendrive/preparar' '{"salas":["101"]}' -cab $anaHx
    Revisar "a la sala 101 le falta su Deep Freeze: no se prepara, y dice por que" ($r.Codigo -eq 422 -and $r.Texto -match 'Laboratorio 101 no est. lista: Falta el instalador de Deep Freeze')
    [void](& $subir 'salas/Sala101/archivos/deepfreeze/DFCloud_Sala101.exe' $mz $anaHx)
    Revisar "sin una cuenta no se prepara nada" ((Pedir POST '/configurar/pendrive/preparar' '{"salas":["101"]}' -cab (& $como '' -Hx)).Codigo -eq 403)
    $p = (Pedir POST '/configurar/pendrive/preparar' '{"salas":["101","102"]}' -cab $anaHx).Texto | ConvertFrom-Json
    $rutas = @($p.archivos | ForEach-Object { $_.ruta })
    Revisar "un operador prepara: motor, salas, programas y claves" (@('INICIAR.bat', 'motor/LabSetup.ps1', 'config/secretos.json', 'programas/7zip/programa.json', 'salas/Sala102/sala.json' | Where-Object { $rutas -notcontains $_ }).Count -eq 0)
    $r = Pedir GET "/configurar/pendrive/$($p.id)/zip" -cab $ana
    $z = & $leerZip $r.Bytes
    Revisar "el nombre del .zip dice para que salas es" ($p.zip -match '^LabSetup_Salas-101-102_\d\d-\d\d-\d{4}\.zip$')
    $mal = foreach ($a in $p.archivos) { $e = $z.GetEntry("LabSetup/$($a.ruta)"); if (-not $e) { $a.ruta; continue }; $ms = New-Object IO.MemoryStream; $s = $e.Open(); $s.CopyTo($ms); $s.Dispose(); if ((Sha256 $ms.ToArray()) -ne $a.sha256) { $a.ruta } }
    Revisar "el .zip trae cada archivo igual, y nada mas" ($r.Codigo -eq 200 -and -not $mal -and $z.Entries.Count -eq $rutas.Count)
    # Lo que Chrome no deja escribir directo se pide junto
    $ns = @(0..($rutas.Count - 1) | Where-Object { $rutas[$_] -like '*.ini' })
    $r2 = Pedir POST "/configurar/pendrive/$($p.id)/aparte" "[$($ns -join ',')]" -cab $anaHx
    $z2 = & $leerZip $r2.Bytes
    Revisar "los .ini, juntos en un .zip y con su ruta" ($r2.Codigo -eq 200 -and $ns.Count -eq 3 -and (@($z2.Entries | ForEach-Object { $_.FullName } | Sort-Object) -join ' ') -eq (@($ns | ForEach-Object { $rutas[$_] } | Sort-Object) -join ' '))
    Revisar "ese .zip: solo quien lo preparo, y solo archivos que existen" ((Pedir POST "/configurar/pendrive/$($p.id)/aparte" '[0]' -cab $jefeHx).Codigo -eq 404 -and (Pedir POST "/configurar/pendrive/$($p.id)/aparte" '[99999]' -cab $anaHx).Codigo -eq 404 -and (Pedir POST "/configurar/pendrive/$($p.id)/aparte" '[]' -cab $anaHx).Codigo -eq 404)
    if ($GuardarZip) { [IO.File]::WriteAllBytes($GuardarZip, $r.Bytes) }
    $n = [array]::IndexOf($rutas, 'config/secretos.json')
    $claves = (Pedir GET "/configurar/pendrive/$($p.id)/$n" -cab $ana).Texto
    Revisar "sus claves: las de esas salas y no las demas" ($claves -match 'clave-del-wifi' -and $claves -match 'id-de-prueba.access' -and $claves -match $token -and $claves -match [regex]::Escape($script:Base) -and $claves -notmatch 'OTRA_RED')
    $n = [array]::IndexOf($rutas, 'config/tecnico.json')
    $t = (Pedir GET "/configurar/pendrive/$($p.id)/$n" -cab $ana).Texto
    Revisar "va a nombre de quien lo preparo, y ofrece a las demas personas" ($t -match '"nombre": "ana@ejemplo.local"' -and @(($t | ConvertFrom-Json).operadores) -contains 'jefe@ejemplo.local')
    Revisar "otra persona no puede bajar lo que preparo" ((Pedir GET "/configurar/pendrive/$($p.id)/zip" -cab $jefe).Codigo -eq 404)
    $p = (Pedir POST '/configurar/pendrive/preparar' '{"salas":["102"]}' -cab $anaHx).Texto | ConvertFrom-Json
    $n = [array]::IndexOf(@($p.archivos | ForEach-Object { $_.ruta }), 'config/secretos.json')
    $claves = (Pedir GET "/configurar/pendrive/$($p.id)/$n" -cab $ana).Texto
    Revisar "solo la sala 102: sin las claves de la 101" ($claves -notmatch 'clave-de' -and $claves -notmatch 'AAAAA' -and @($p.archivos | Where-Object { $_.ruta -like 'programas/netsupport*' -or $_.ruta -like '*Sala101*' }).Count -eq 0)
    $r = Pedir GET '/admin/historial?seccion=Pendrives' -cab $jefe
    Revisar "cada preparacion queda en el historial" ($r.Texto -match 'Prepar. un pendrive con Laboratorio 101, Sala de prueba sin dominio')
    Detener-Contenedor $c1

    Iniciar-Contenedor $c1 @("LABSETUP_TOKEN=$token", 'LABSETUP_ACCESO=validar', 'LABSETUP_CF_EQUIPO=equipo-de-prueba.invalid', 'LABSETUP_CF_AUD=aud-de-prueba')
    $r = Pedir GET '/' -cab @{ 'Cf-Access-Jwt-Assertion' = 'eyJhbGciOiJSUzI1NiIsImtpZCI6IngifQ.eyJhdWQiOiJ4In0.ZmFsc2E' }
    Revisar "validar: JWT falso -> 403" ($r.Codigo -eq 403)
    Revisar "validar: sin JWT -> 403" ((Pedir GET '/api/v1/ping' -cab $auth).Codigo -eq 403)
    Detener-Contenedor $c1

    # ================================================================ configuracion invalida
    Write-Host "`n== Configuracion invalida ==" -ForegroundColor Cyan
    $ErrorActionPreference = 'Continue'
    $salida = docker run --rm -e LABSETUP_ACCESO=validar $Imagen 2>&1 | Out-String
    $ErrorActionPreference = 'Stop'
    Revisar "validar sin equipo -> no arranca y lo explica" ($salida -match 'LABSETUP_CF_EQUIPO')
    $ErrorActionPreference = 'Continue'
    $salida = docker run --rm -e LABSETUP_LLAVE=corta $Imagen 2>&1 | Out-String
    $ErrorActionPreference = 'Stop'
    Revisar "llave muy corta -> no arranca y lo explica, sin mostrarla" ($salida -match 'LABSETUP_LLAVE es muy corta')
} finally {
    Detener-Contenedor $c1
}

Write-Host "`nRESULTADO: $(if ($script:Fallos) { "$script:Fallos prueba(s) FALLARON" } else { 'todas las pruebas pasaron' })" -ForegroundColor $(if ($script:Fallos) { 'Red' } else { 'Green' })
exit $(if ($script:Fallos) { 1 } else { 0 })
