# Config.ps1 - lee config\tecnico.json, config\secretos.json, salas\*\sala.json y programas\*\programa.json
# (formato en docs/formato-datos.md) y los deja en objetos normalizados.

function Completar-Pendrive([string]$base) {
    # Chrome y Edge no dejan que el dashboard escriba algunos tipos de archivo (.ini, .cfg, .dll...): cuando el pendrive se
    # escribe directo, vienen juntos en config\aparte.zip. Aqui se ponen en su lugar, y se quitan los que puso el .zip anterior
    # y ya no van. config\aparte.txt recuerda que se puso: primera linea, el SHA-256 del .zip; el resto, las rutas.
    $zip = Join-Path $base 'config\aparte.zip'
    if (-not (Test-Path $zip)) { return }
    $nota = Join-Path $base 'config\aparte.txt'
    $antes = @(if (Test-Path $nota) { [IO.File]::ReadAllLines($nota) })
    $suma = (Get-FileHash $zip -Algorithm SHA256).Hash
    $raiz = [IO.Path]::GetFullPath($base).TrimEnd('\') + '\'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = $null
    try {
        $z = [IO.Compression.ZipFile]::OpenRead($zip)
        $rutas = @{}
        foreach ($e in $z.Entries) {
            $d = [IO.Path]::GetFullPath((Join-Path $base $e.FullName))
            if (-not $d.StartsWith($raiz, [StringComparison]::OrdinalIgnoreCase)) { throw "config\aparte.zip trae una ruta que no corresponde: $($e.FullName)" }
            $rutas[$e.FullName] = $true
            # Ya puesto por este mismo .zip
            if ($antes.Count -and $antes[0] -eq $suma -and (Test-Path -LiteralPath $d) -and (Get-Item -LiteralPath $d -Force).Length -eq $e.Length) { continue }
            [void][IO.Directory]::CreateDirectory((Split-Path $d -Parent))
            [IO.Compression.ZipFileExtensions]::ExtractToFile($e, $d, $true)
        }
        foreach ($v in @($antes | Select-Object -Skip 1)) {
            if (-not $v -or $rutas.ContainsKey($v)) { continue }
            $d = [IO.Path]::GetFullPath((Join-Path $base $v))
            if ($d.StartsWith($raiz, [StringComparison]::OrdinalIgnoreCase)) { Remove-Item -LiteralPath $d -Force -ErrorAction SilentlyContinue }
        }
        if (-not $antes.Count -or $antes[0] -ne $suma) { [IO.File]::WriteAllLines($nota, [string[]](@($suma) + @($rutas.Keys | Sort-Object))) }
    } catch {
        throw "No se pudieron poner en su lugar los archivos de config\aparte.zip ($($_.Exception.Message)). Revisa que el pendrive tenga espacio y no este protegido contra escritura."
    } finally { if ($z) { $z.Dispose() } }
}

function Leer-Configuracion([string]$base) {
    $cfg = [pscustomobject]@{
        Base        = $base
        DirSalas    = Join-Path $base 'salas'
        DirProgramas = Join-Path $base 'programas'
        DirLogs     = Join-Path $base 'logs'
        Tecnico     = '(sin perfil)'   # quien configura: el dueno, hasta que se pregunta (Elegir-Operador)
        Dueno       = ''               # quien preparo el pendrive
        Operadores  = @()              # a quienes se ofrece al preguntar quien configura
        Contacto    = ''
        Secretos    = $null
        Salas       = @()
        Problemas   = New-Object System.Collections.Generic.List[string]   # salas o archivos con errores
        Dashboard   = [pscustomobject]@{ Url = ''; Token = ''; CfId = ''; CfSecreto = '' }
        Programas   = @{}   # cache por id
    }

    if (-not (Test-Path $cfg.DirSalas)) { throw "No existe la carpeta $($cfg.DirSalas). Vuelve a preparar el pendrive." }

    $rutaTec = Join-Path $base 'config\tecnico.json'
    if (Test-Path $rutaTec) {
        $t = Leer-Json $rutaTec
        $cfg.Tecnico = Valor $t.nombre '(sin perfil)'
        $cfg.Dueno = [string](Valor $t.nombre '')
        # El dueno primero: es quien lo usa casi siempre
        $cfg.Operadores = @(@($cfg.Dueno) + @($t.operadores | ForEach-Object { ([string]$_).Trim() }) | Where-Object { $_ } | Select-Object -Unique)
        $cfg.Contacto = Valor $t.contacto ''
    } else { $cfg.Problemas.Add("Falta config\tecnico.json: los reportes saldran sin tecnico.") }

    $rutaSec = Join-Path $base 'config\secretos.json'
    if (Test-Path $rutaSec) {
        $cfg.Secretos = Leer-Json $rutaSec
        $d = $cfg.Secretos.dashboard
        if ($d) {
            $cfg.Dashboard.Url       = ([string](Valor $d.url '')).TrimEnd('/')
            $cfg.Dashboard.Token     = [string](Valor $d.token '')
            $cfg.Dashboard.CfId      = [string](Valor $d.cfAccessClientId '')
            $cfg.Dashboard.CfSecreto = [string](Valor $d.cfAccessClientSecret '')
        }
    } else {
        $cfg.Secretos = [pscustomobject]@{}
        $cfg.Problemas.Add("Falta config\secretos.json: las claves (Wi-Fi, cuentas, Office, NetSupport) se piden o fallan.")
    }

    $salas = New-Object System.Collections.Generic.List[object]
    foreach ($d in Get-ChildItem $cfg.DirSalas -Directory -ErrorAction SilentlyContinue) {
        $ruta = Join-Path $d.FullName 'sala.json'
        if (-not (Test-Path $ruta)) { continue }
        try { $salas.Add((Convertir-Sala (Leer-Json $ruta) $d.FullName)) }
        catch { $cfg.Problemas.Add("salas\$($d.Name): $($_.Exception.Message)") }
    }
    $cfg.Salas = @($salas | Sort-Object Id)

    # Un prefijo no puede ser el comienzo de otro: el nombre del equipo seria ambiguo
    foreach ($a in $cfg.Salas) {
        foreach ($b in $cfg.Salas) {
            if ($a.Id -ne $b.Id -and $b.Prefijo.StartsWith($a.Prefijo)) {
                $cfg.Problemas.Add("El prefijo de la sala $($a.Id) ($($a.Prefijo)) es el comienzo del de la sala $($b.Id) ($($b.Prefijo)).")
            }
        }
    }
    return $cfg
}

function Convertir-Sala($j, [string]$dir) {
    if (-not $j.id) { throw "sala.json sin 'id'" }
    $id = [string]$j.id
    if ($id -notmatch '^[A-Za-z0-9-]+$') { throw "id '$id' invalido (solo letras, numeros y -)" }

    $n = $j.nomenclatura
    if (-not $n) { throw "sala.json sin 'nomenclatura'" }
    $dig = [int](Valor $n.digitosEquipo 2)
    if ($dig -lt 1 -or $dig -gt 4) { throw "digitosEquipo debe estar entre 1 y 4" }
    $pref = [string](Valor $n.prefijo '')
    if (-not $pref) { $pref = '{0}{1}{2}{3}{4}{5}{6}' -f $n.sede, $n.ambito, $n.tipo, $n.torre, $n.piso, $n.uso, $n.codigoSala }
    $pref = $pref.Trim().ToUpper()
    if ($pref -notmatch '^[A-Z0-9-]+$') { throw "prefijo '$pref' invalido (solo A-Z, 0-9 y -)" }
    if ($pref.Length + $dig -gt 15) { throw "prefijo '$pref' + $dig digitos pasa de 15 caracteres (limite de Windows)" }
    $numProf = if ($null -eq $n.numeroProfesor) { '' } else { ([string]$n.numeroProfesor).Trim() }
    if ($numProf) {
        if ($numProf -notmatch '^\d+$') { throw "numeroProfesor '$numProf' no es un numero" }
        $numProf = $numProf.PadLeft($dig, '0')
    }
    $cantidad = [int](Valor $n.cantidadEquipos ([Math]::Pow(10, $dig) - 1))

    $r = $j.red
    $red = [pscustomobject]@{ Tipo = ([string](Valor $r.tipo 'wifi')).ToLower(); Ssid = [string](Valor $r.ssid '') }
    if ($red.Tipo -notin 'wifi', 'cable') { throw "red.tipo debe ser 'wifi' o 'cable'" }
    if ($red.Tipo -eq 'wifi' -and -not $red.Ssid) { throw "red wifi sin 'ssid'" }

    $dm = $j.dominio
    $dom = [pscustomobject]@{
        Unir    = [bool](Valor $dm.unir $false)
        Fqdn    = [string](Valor $dm.fqdn '')
        Netbios = [string](Valor $dm.netbios '')
        OU      = [string](Valor $dm.ou '')
    }
    if ($dom.Unir -and (-not $dom.Fqdn -or -not $dom.Netbios)) { throw "dominio.unir=true necesita 'fqdn' y 'netbios'" }

    $m = $j.modulos
    $nss = [pscustomobject]@{
        Activo   = [bool](Valor $m.netsupport.activo $false)
        RoomSpec = [string](Valor $m.netsupport.roomSpec '')
        Tutor    = [bool](Valor $m.netsupport.tutorEnProfesor $true)
    }
    if ($nss.Activo -and -not $nss.RoomSpec) { throw "netsupport activo sin 'roomSpec'" }
    $off = [pscustomobject]@{
        Activo   = [bool](Valor $m.office.activo $false)
        Claves   = [string](Valor $m.office.claves '')
        SinClave = @($m.office.productosSinClave | Where-Object { $_ })
    }
    if ($off.Activo -and -not $off.Claves) { throw "office activo sin 'claves' (conjunto de secretos.office)" }
    $df = [pscustomobject]@{
        Activo     = [bool](Valor $m.deepfreeze.activo $false)
        Instalador = ''
        EnProfesor = [bool](Valor $m.deepfreeze.enProfesor $false)
    }
    if ($df.Activo) {
        if (-not $m.deepfreeze.instalador) { throw "deepfreeze activo sin 'instalador'" }
        $df.Instalador = Join-Path $dir (([string]$m.deepfreeze.instalador) -replace '/', '\')
    }

    $progs = @(foreach ($p in @($j.programas)) {
        if (-not $p) { continue }
        $ap = ([string](Valor $p.aplicaA 'todos')).ToLower()
        if ($ap -notin 'todos', 'alumnos', 'profesor') { throw "programa '$($p.id)': aplicaA debe ser todos, alumnos o profesor" }
        [pscustomobject]@{ Id = [string]$p.id; AplicaA = $ap }
    })

    [pscustomobject]@{
        Id             = $id
        Nombre         = [string](Valor $j.nombre "Sala $id")
        ConfiguradaPor = [string](Valor $j.configuradaPor '')
        Dir            = $dir
        Prefijo        = $pref
        Digitos        = $dig
        NumProfesor    = $numProf
        Cantidad       = $cantidad
        Red            = $red
        Dominio        = $dom
        AutoAlumno     = [string](Valor $j.autologon.alumno '')
        AutoProfesor   = [string](Valor $j.autologon.profesor '')
        NetSupport     = $nss
        Office         = $off
        DeepFreeze     = $df
        Programas      = $progs
    }
}

# ------------------------------------------------------------------ salas y nombres
function Get-Sala([string]$id) { $script:Cfg.Salas | Where-Object { $_.Id -eq $id } | Select-Object -First 1 }

function Get-SalaDeEquipo([string]$nombre) {
    # Busca la sala cuyo prefijo + N digitos coincide con el nombre. Si hay varias, gana el prefijo mas largo.
    $mejor = $null
    foreach ($s in $script:Cfg.Salas) {
        if ($nombre -match "^$([regex]::Escape($s.Prefijo))(\d{$($s.Digitos)})$") {
            if (-not $mejor -or $s.Prefijo.Length -gt $mejor.Sala.Prefijo.Length) {
                $mejor = [pscustomobject]@{ Sala = $s; Numero = $Matches[1] }
            }
        }
    }
    return $mejor
}

function Nombre-Equipo($sala, [string]$numero) { "$($sala.Prefijo)$($numero.PadLeft($sala.Digitos, '0'))" }

function Test-NumeroValido($sala, [string]$numero) {
    if ($numero -notmatch '^\d+$' -or $numero.Length -gt $sala.Digitos) { return $false }
    $numero = $numero.PadLeft($sala.Digitos, '0')
    if ($sala.NumProfesor -and $numero -eq $sala.NumProfesor) { return $true }
    $n = [int]$numero
    return ($n -ge 1 -and $n -le $sala.Cantidad)
}

function Test-EsProfesor($sala, [string]$numero) {
    return [bool]($sala.NumProfesor -and $numero.PadLeft($sala.Digitos, '0') -eq $sala.NumProfesor)
}

function Test-Aplica([string]$aplicaA, [bool]$profesor) {
    switch ($aplicaA) { 'alumnos' { -not $profesor } 'profesor' { $profesor } default { $true } }
}

# ------------------------------------------------------------------ cuentas y secretos
function Get-CuentaAutologon($sala, [bool]$profesor) { if ($profesor) { $sala.AutoProfesor } else { $sala.AutoAlumno } }

function Split-Cuenta([string]$cuenta) {
    # "DOMINIO\usuario" o ".\usuario" (cuenta local de este equipo)
    $dom, $usr = if ($cuenta -match '^(.*?)\\(.+)$') { $Matches[1], $Matches[2] } else { '.', $cuenta }
    $local = ($dom -eq '.' -or $dom -eq '')
    [pscustomobject]@{ Dominio = $(if ($local) { $env:COMPUTERNAME } else { $dom }); Usuario = $usr; Local = $local; Texto = $cuenta }
}

function Get-ClaveCuenta([string]$cuenta) { [string](Valor (Get-PropiedadTexto $script:Cfg.Secretos.cuentas $cuenta) '') }
function Get-ClaveRed([string]$ssid)      { [string](Valor (Get-PropiedadTexto $script:Cfg.Secretos.redes $ssid) '') }

# ------------------------------------------------------------------ programas extra
function Get-Programa([string]$id) {
    if ($script:Cfg.Programas.ContainsKey($id)) { return $script:Cfg.Programas[$id] }
    $dir = Join-Path $script:Cfg.DirProgramas $id
    $ruta = Join-Path $dir 'programa.json'
    if (-not (Test-Path $ruta)) { throw "No existe programas\$id\programa.json" }
    $j = Leer-Json $ruta
    $tipo = ([string](Valor $j.tipo '')).ToLower()
    if ($tipo -notin 'msi', 'exe-silencioso', 'asistente', 'copiar', 'comando') { throw "programas\${id}: tipo '$tipo' desconocido" }
    if (-not $j.instalador) { throw "programas\${id}: falta 'instalador'" }
    $v = $j.verificar
    $p = [pscustomobject]@{
        Id            = $id
        Nombre        = [string](Valor $j.nombre $id)
        Tipo          = $tipo
        Dir           = $dir
        Instalador    = Join-Path $dir (([string]$j.instalador) -replace '/', '\')
        Argumentos    = [string](Valor $j.argumentos '')
        CodigosOk     = @(if ($j.codigosOk) { $j.codigosOk | ForEach-Object { [int]$_ } } else { 0, 3010, 1641 })
        TiempoMaxMin  = [int](Valor $j.tiempoMaximoMin 20)
        Destino       = [string](Valor $j.destino '')
        AccesoDirecto = $j.accesoDirecto
        VerTipo       = ([string](Valor $v.tipo 'ninguno')).ToLower()
        VerValor      = [string](Valor $v.valor '')
        Acciones      = @($j.acciones | Where-Object { $_ })
    }
    if ($p.VerTipo -notin 'archivo', 'desinstalar', 'ninguno') { throw "programas\${id}: verificar.tipo '$($p.VerTipo)' desconocido" }
    if ($p.Tipo -eq 'copiar' -and -not $p.Destino) { throw "programas\${id}: tipo copiar sin 'destino'" }
    $script:Cfg.Programas[$id] = $p
    return $p
}
