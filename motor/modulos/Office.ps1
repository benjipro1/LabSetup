# Office.ps1 - activacion de Office (MAK) con ospp.vbs y verificacion del estado REAL de cada licencia.
#   Claves: secretos.json -> office { "<conjunto>": [ { "nombre": "...", "clave": "XXXXX-..." } ] }
#   La sala elige el conjunto (modulos.office.claves) y los productos sin clave (productosSinClave).
# Hallazgo: contar "activation successful" daba OK aunque Office/Project quedaran sin licencia. Se lee
# "ospp.vbs /dstatus" y se exige LICENSED por clave, cruzando con lo instalado (ProductReleaseIds).

function Get-OSPP {
    @("$env:ProgramFiles\Microsoft Office\Office16\OSPP.VBS", "${env:ProgramFiles(x86)}\Microsoft Office\Office16\OSPP.VBS") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}

function Get-ClavesOffice($sala) {
    $lista = Get-PropiedadTexto $script:Cfg.Secretos.office $sala.Office.Claves
    foreach ($c in @($lista)) {
        if ($c -and ([string]$c.clave) -match '^\s*([A-Z0-9]{5}(-[A-Z0-9]{5}){4})\s*$') {
            [pscustomobject]@{ Nombre = [string](Valor $c.nombre 'Office'); Clave = $Matches[1] }
        }
    }
}

function Activar-Office($sala) {
    Paso "Office (claves: $($sala.Office.Claves))"
    $ospp = Get-OSPP
    if (-not $ospp) { Falla "No se encontro OSPP.VBS (Office no instalado?)"; return }
    $claves = @(Get-ClavesOffice $sala)
    if (-not $claves) { Falla "No hay claves validas en secretos.json -> office -> '$($sala.Office.Claves)'"; return }

    $rechazadas = @()
    foreach ($c in $claves) {
        Write-Host "  $($c.Nombre) -> XXXXX-...-$($c.Clave.Substring(24))"
        $r = cscript //nologo "$ospp" /inpkey:$($c.Clave) | Out-String
        # OJO: el mensaje de fallo dice "UNSUCCESSFUL", que tambien contiene "successful"
        if ($r -notmatch 'successful' -or $r -match 'unsuccessful|ERROR CODE') {
            Falla "Office RECHAZO la clave de $($c.Nombre) (...$($c.Clave.Substring(24)))"
            ($r -split "`r?`n") | Where-Object { $_ -match 'ERROR|unsuccessful' } | ForEach-Object { Write-Host "      $($_.Trim())" -ForegroundColor Red }
            Aviso "Si el error es 0xC004F069 u otro de 'SKU', la clave es de OTRA edicion que la instalada."
            $rechazadas += $c.Clave
            continue
        }
        OK "Clave instalada"
    }
    for ($intento = 1; $intento -le 2; $intento++) {
        $null = cscript //nologo "$ospp" /act
        $lic = @(Get-LicenciasOffice $ospp)
        $pendientes = @($claves | Where-Object { $rechazadas -notcontains $_.Clave } |
                        Where-Object { $k = $_.Clave.Substring(24); -not ($lic | Where-Object { $_.Ultimos5 -eq $k -and $_.Licenciada }) })
        if (-not $pendientes -or $intento -eq 2) { break }
        Aviso "Hay claves sin activar; se reintenta en 15 s (puede ser una falla momentanea de red)..."
        Start-Sleep -Seconds 15
    }
    Comprobar-Office $claves $lic $sala.Office.SinClave
}

function Comprobar-Office($claves, $lic, $sinClave) {
    # Usado por la fase 2 (despues de activar) y por la fase 3. Cada problema real cuenta como error.
    # 1) Cada clave debe quedar LICENSED
    foreach ($c in $claves) {
        $k = $c.Clave.Substring(24)
        $l = $lic | Where-Object { $_.Ultimos5 -eq $k } | Select-Object -First 1
        if (-not $l)           { Falla "$($c.Nombre) (...$k): la clave NO esta instalada en Office" }
        elseif ($l.Licenciada) { OK "$($c.Nombre) (...$k): ACTIVADA - $($l.Nombre)" }
        else                   { Falla "$($c.Nombre) (...$k): $($l.Estado) $($l.Error) - $($l.Nombre)" }
    }
    # 2) Lo INSTALADO debe estar cubierto por una licencia activada (con el anio: Visio 2021 no cubre Visio 2024)
    $instalados = @(Get-ProductosOffice)
    if ($instalados) { Info "Productos instalados: $($instalados -join ', ')" }
    foreach ($p in $instalados) {
        $base = $p -replace '(Volume|Retail)$', ''
        if ($lic | Where-Object { $_.Licenciada -and $_.Nombre -match [regex]::Escape($base) }) { continue }
        $gracia = $lic | Where-Object { $_.Nombre -match [regex]::Escape($base) -and $_.Estado -match 'GRACE' } | Select-Object -First 1
        if (@($sinClave) -contains $p) { Aviso "$p sin activar (no hay clave para el; funciona hasta que termine el periodo de gracia)" }
        elseif ($gracia) { Falla "$p SIN ACTIVAR: solo tiene la clave generica KMS de la imagen (...$($gracia.Ultimos5)) en periodo de gracia" }
        else { Falla "$p esta instalado pero NINGUNA licencia activada lo cubre" }
    }
    # 3) Otras licencias no activadas de la imagen: solo informativo
    $bases = @($instalados | ForEach-Object { $_ -replace '(Volume|Retail)$', '' })
    $lic | Where-Object { -not $_.Licenciada -and ($claves.Clave | ForEach-Object { $_.Substring(24) }) -notcontains $_.Ultimos5 } |
        Where-Object { $n = $_.Nombre; -not ($bases | Where-Object { $n -match [regex]::Escape($_) }) } |
        ForEach-Object { Info "Otra licencia sin activar en la imagen: $($_.Nombre) (...$($_.Ultimos5)) $($_.Estado) $($_.Error)" }
}

function Get-LicenciasOffice($ospp) {
    $txt = cscript //nologo "$ospp" /dstatus | Out-String
    foreach ($bloque in ($txt -split '-{20,}')) {
        if ($bloque -notmatch 'LICENSE NAME:\s*(.+)') { continue }
        $nombre = $Matches[1].Trim()
        $estado = if ($bloque -match 'LICENSE STATUS:\s*(.+)') { $Matches[1].Trim() } else { '' }
        [pscustomobject]@{
            Nombre     = $nombre
            Estado     = $estado
            Licenciada = $estado -match 'LICENSED' -and $estado -notmatch 'UNLICENSED|NOTIFICATION'
            Ultimos5   = if ($bloque -match 'Last 5 characters of installed product key:\s*(\S+)') { $Matches[1].Trim() } else { '' }
            Error      = if ($bloque -match 'ERROR CODE:\s*(\S+)') { "(error $($Matches[1].Trim()))" } else { '' }
        }
    }
}

function Get-ProductosOffice {
    $ids = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Office\ClickToRun\Configuration' -ErrorAction SilentlyContinue).ProductReleaseIds
    if ($ids) { $ids -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^(ProPlus|Standard|Professional|Project|Visio)' } }
}

function Verificar-Office($sala, [bool]$congelado) {
    $ospp = Get-OSPP
    $claves = @(Get-ClavesOffice $sala)
    if (-not $ospp) { Falla "Office no esta instalado (falta OSPP.VBS)"; return }
    if (-not $claves) { Falla "No hay claves en secretos.json -> office -> '$($sala.Office.Claves)'"; return }
    $antes = $script:Errores
    Comprobar-Office $claves @(Get-LicenciasOffice $ospp) $sala.Office.SinClave
    if ($script:Errores -gt $antes) {
        if ($congelado) {
            Aviso "Equipo CONGELADO: activar ahora se perderia al reiniciar. Descongelalo y repite la verificacion."
        } elseif (Confirmar "Office tiene licencias pendientes. Activar ahora?") {
            $script:Errores = $antes   # se vuelve a evaluar desde cero
            Activar-Office $sala
        }
    }
}
