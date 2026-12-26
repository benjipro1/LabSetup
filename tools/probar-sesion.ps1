<#
    probar-sesion.ps1 - Prueba "Iniciar sesion" de LabSetup.exe (la usa la CI). Tarda unos segundos.

    Uso: tools\probar-sesion.ps1 -Exe <LabSetup.exe>                      hace de navegador y de dashboard
         tools\probar-sesion.ps1 -Exe <LabSetup.exe> -Dashboard http://127.0.0.1:18080
             con un dashboard de PRUEBA en modo LABSETUP_ACCESO=confiar (la cuenta es ana@ejemplo.local)
    No abre ninguna ventana ni el navegador. Sale con 1 si algo falla.
#>
param([Parameter(Mandatory)][string]$Exe, [string]$Dashboard = '', [string]$Dest = (Join-Path $env:TEMP 'labsetup-sesion'))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Net.Http
$script:Fallos = 0
function Revisar($nombre, $cond) { if ($cond) { Write-Host "  PASA  $nombre" -ForegroundColor Green } else { Write-Host "  FALLA $nombre" -ForegroundColor Red; $script:Fallos++ } }
$Exe = (Resolve-Path $Exe).ProviderPath
if ((Test-Path $Dest) -and -not (Test-Path "$Dest\sesion-prueba.txt")) { throw "$Dest ya existe y no es de esta prueba: elige otra carpeta" }
Remove-Item $Dest -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $Dest | Out-Null
'Carpeta de tools\probar-sesion.ps1' | Set-Content "$Dest\sesion-prueba.txt"
$base = if ($Dashboard) { $Dashboard.TrimEnd('/') } else { 'http://127.0.0.1:9' }
$h = New-Object System.Net.Http.HttpClientHandler; $h.AllowAutoRedirect = $false; $h.UseCookies = $false; $h.UseProxy = $false
$http = New-Object System.Net.Http.HttpClient($h); $http.Timeout = [TimeSpan]::FromSeconds(10)

function Pedir([string]$url, [string]$formulario) {
    $m = New-Object System.Net.Http.HttpRequestMessage($(if ($formulario) { 'POST' } else { 'GET' }), $url)
    if ($url.StartsWith($base)) {
        [void]$m.Headers.TryAddWithoutValidation('Cf-Access-Jwt-Assertion', 'x.y.z')
        [void]$m.Headers.TryAddWithoutValidation('Cf-Access-Authenticated-User-Email', 'ana@ejemplo.local')
    }
    if ($formulario) { $m.Content = New-Object System.Net.Http.StringContent($formulario, [Text.Encoding]::UTF8, 'application/x-www-form-urlencoded') }
    $r = $http.SendAsync($m).GetAwaiter().GetResult()
    [pscustomobject]@{ Codigo = [int]$r.StatusCode; Lugar = [string]$r.Headers.Location; Texto = $r.Content.ReadAsStringAsync().GetAwaiter().GetResult() }
}

function Iniciar-Programa([string]$datos, [string]$programa = $Exe, [string]$direccion = $base) {
    # Lanza el programa y devuelve la direccion que habria abierto en el navegador
    $archivo = "$datos.url"; Remove-Item $archivo -ErrorAction SilentlyContinue
    $env:LABSETUP_PRUEBA_NAVEGADOR = $archivo
    $script:Proceso = Start-Process $programa -ArgumentList "--datos `"$datos`" --iniciar-sesion $direccion" -PassThru
    for ($i = 0; $i -lt 100 -and -not (Test-Path $archivo); $i++) { Start-Sleep -Milliseconds 100 }
    Start-Sleep -Milliseconds 200
    $u = [Uri][IO.File]::ReadAllText($archivo)
    if ($u.Query -notmatch '^\?puerto=(\d+)&estado=([0-9a-f]{32})$') { throw "Direccion inesperada: $u" }
    [pscustomobject]@{ Url = $u.AbsoluteUri; Puerto = $Matches[1]; Estado = $Matches[2] }
}

function Volver-Al-Programa($p, [string]$nombre) {
    # Lo que hace el navegador despues de confirmar el nombre
    $n = [Uri]::EscapeDataString($nombre)
    if ($Dashboard) { $r = Pedir "$base/conectar" "puerto=$($p.Puerto)&estado=$($p.Estado)&nombre=$n"; $script:Vuelta = $r.Lugar }
    else { $script:Vuelta = "http://127.0.0.1:$($p.Puerto)/cuenta?estado=$($p.Estado)&nombre=$n&correo=ana%40ejemplo.local" }
    Pedir $script:Vuelta
}

try {
    Write-Host "`n== Primera vez =="
    $datos = "$Dest\datos"
    $p = Iniciar-Programa $datos
    if ($Dashboard) {
        $r = Pedir $p.Url
        Revisar "el dashboard muestra la cuenta y pide el nombre" ($r.Codigo -eq 200 -and $r.Texto -match 'ana@ejemplo\.local' -and $r.Texto -match 'name="nombre"')
    }
    $mudo = New-Object Net.Sockets.TcpClient('127.0.0.1', [int]$p.Puerto)   # el navegador abre conexiones de mas
    Revisar "una respuesta con otro estado no se acepta" ((Pedir "http://127.0.0.1:$($p.Puerto)/cuenta?estado=00000000000000000000000000000000&nombre=Intruso&correo=x%40y.z").Codigo -eq 404 -and -not $script:Proceso.HasExited)
    $nombre = "Ana P$([char]0xE9)rez"
    $r = Volver-Al-Programa $p $nombre
    Revisar "la respuesta vuelve solo a este PC" ($script:Vuelta.StartsWith("http://127.0.0.1:$($p.Puerto)/cuenta?"))
    Revisar "el navegador termina en la pagina de listo" ($r.Codigo -eq 302 -and $r.Lugar -eq "$base/conectar/listo")
    Revisar "el programa termina" ($script:Proceso.WaitForExit(10000)); $mudo.Close()
    $archivo = "$datos\perfiles\ana-perez.json"
    $t = [IO.File]::ReadAllText($archivo) | ConvertFrom-Json
    Revisar "perfil: nombre con tildes, cuenta y contacto" ($t.nombre -eq $nombre -and $t.cuenta -eq 'ana@ejemplo.local' -and $t.contacto -eq 'ana@ejemplo.local')
    Revisar "perfil: sin datos de sala, con los valores de siempre" ($t.predeterminados.nomenclatura.sede -eq '' -and $t.predeterminados.nomenclatura.digitosEquipo -eq 2 -and $t.predeterminados.nomenclatura.numeroProfesor -eq '00' -and -not $t.predeterminados.dominio.unir)
    $a = [IO.File]::ReadAllText("$datos\ajustes.json") | ConvertFrom-Json
    Revisar "ajustes: recuerda el perfil y la direccion" ($a.perfil -eq $nombre -and $a.dashboard -eq $base)

    Write-Host "`n== Otra vez, con otro nombre =="
    $t.contacto = 'anexo 1234'; $t.predeterminados.nomenclatura.sede = 'SE'
    [IO.File]::WriteAllText($archivo, ($t | ConvertTo-Json -Depth 8))
    $p = Iniciar-Programa $datos
    if ($Dashboard) { Revisar "el dashboard recuerda el nombre" ((Pedir $p.Url).Texto -match "Hola, $nombre") }
    # Con el dashboard manda el nombre que ya tiene: ahi solo lo cambia un administrador
    $nuevo = if ($Dashboard) { $nombre } else { 'Ana P. Soto' }
    [void](Volver-Al-Programa $p 'Ana P. Soto'); [void]$script:Proceso.WaitForExit(10000)
    $perfiles = @(Get-ChildItem "$datos\perfiles" -Filter *.json)
    $t = [IO.File]::ReadAllText($perfiles[0].FullName) | ConvertFrom-Json
    Revisar "es el mismo perfil: conserva sus valores y su contacto" ($perfiles.Count -eq 1 -and $t.nombre -eq $nuevo -and $t.contacto -eq 'anexo 1234' -and $t.predeterminados.nomenclatura.sede -eq 'SE')

    Write-Host "`n== Programa bajado desde el dashboard (trae la direccion) =="
    $bajado = "$Dest\LabSetup.exe"
    [IO.File]::WriteAllBytes($bajado, [IO.File]::ReadAllBytes($Exe) + [Text.Encoding]::ASCII.GetBytes("`nLABSETUP-DASHBOARD=$base`n"))
    $p = Iniciar-Programa "$Dest\datos2" $bajado 'auto'
    Revisar "sabe donde iniciar sesion sin escribir nada" ($p.Url.StartsWith("$base/conectar?"))
    [void](Volver-Al-Programa $p $nombre); [void]$script:Proceso.WaitForExit(10000)
    Revisar "y queda con el perfil listo" (Test-Path "$Dest\datos2\perfiles\ana-perez.json")
    $script:Proceso = Start-Process $Exe -ArgumentList "--datos `"$Dest\datos3`" --iniciar-sesion auto" -PassThru; [void]$script:Proceso.WaitForExit(10000)
    Revisar "sin direccion no abre nada" ((Get-Content "$Dest\datos3\sesion.log" -Raw) -match 'Direccion no valida')
} finally {
    Remove-Item Env:\LABSETUP_PRUEBA_NAVEGADOR -ErrorAction SilentlyContinue
    if ($script:Proceso -and -not $script:Proceso.HasExited) { $script:Proceso.Kill() }
}
Write-Host "`nRESULTADO: $(if ($script:Fallos) { "$script:Fallos prueba(s) FALLARON" } else { 'todas las pruebas pasaron' })" -ForegroundColor $(if ($script:Fallos) { 'Red' } else { 'Green' })
exit $(if ($script:Fallos) { 1 } else { 0 })
