# Prueba en seco del motor de LabSetup con el pendrive de ejemplo.
# Uso: tools\probar-motor.ps1 -Dest <carpeta temporal>   (no toca el sistema salvo HKCU\Software\LabSetupPrueba,
#      que se borra, y un servidor HTTP de prueba en localhost:<Puerto> que hace de dashboard)
param([string]$Dest = (Join-Path $env:TEMP 'labsetup-prueba'), [string]$Repo = (Split-Path $PSScriptRoot -Parent), [int]$Puerto = 8765)
$ErrorActionPreference = 'Stop'
function Revisar($nombre, $cond) { if ($cond) { Write-Host "  PASA  $nombre" -ForegroundColor Green } else { Write-Host "  FALLA $nombre" -ForegroundColor Red; $script:Fallos++ } }
$script:Fallos = 0

# ---------- armar pendrive de prueba ----------
Remove-Item $Dest -Recurse -Force -ErrorAction SilentlyContinue
$p = Join-Path $Dest 'LabSetup'
Copy-Item "$Repo\ejemplos\LabSetup" $p -Recurse
Rename-Item "$p\config\tecnico.ejemplo.json" 'tecnico.json'
Rename-Item "$p\config\secretos.ejemplo.json" 'secretos.json'
Copy-Item "$Repo\motor\raiz\*" $p
New-Item -ItemType Directory "$p\motor" | Out-Null
Copy-Item "$Repo\motor\LabSetup.ps1", "$Repo\motor\Diagnostico.ps1" "$p\motor"
Copy-Item "$Repo\motor\modulos" "$p\motor\modulos" -Recurse
foreach ($f in 'programas\7zip\7z2408-x64.exe', 'programas\visor-ejemplo\VisorEjemplo.msi', 'programas\autologon\Autologon64.exe', 'salas\Sala101\archivos\deepfreeze\DFCloud_Sala101.exe') {
    New-Item -ItemType File -Force (Join-Path $p $f) | Out-Null
}
# dashboard local de prueba
$sec = Get-Content "$p\config\secretos.json" -Raw | ConvertFrom-Json
$sec.dashboard.url = "http://localhost:$Puerto"; $sec.dashboard.token = 'token-prueba'
$sec | ConvertTo-Json -Depth 6 | Set-Content "$p\config\secretos.json" -Encoding UTF8

# ---------- cargar el motor ----------
$BASE = $p
$script:Version = 'prueba'
foreach ($m in 'Comun', 'Config', 'Registro', 'Red', 'Instalador', 'NetSupport', 'Office', 'DeepFreeze', 'Fases') { . "$p\motor\modulos\$m.ps1" }
function Read-Host { param($t) '' }        # sin interaccion
function Confirmar { param($t) $true }
$script:Cfg = Leer-Configuracion $BASE

Write-Host "`n== Configuracion =="
Revisar "2 salas leidas" (@($script:Cfg.Salas).Count -eq 2)
Revisar "sin problemas de configuracion" ($script:Cfg.Problemas.Count -eq 0)
$s1 = Get-Sala '101'; $s2 = Get-Sala '102'
Revisar "prefijo 101 = SEDWSA01LC01" ($s1.Prefijo -eq 'SEDWSA01LC01')
Revisar "102 sin profesor" ($s2.NumProfesor -eq '')
Revisar "102 red cable y sin dominio" ($s2.Red.Tipo -eq 'cable' -and -not $s2.Dominio.Unir)
$d = Get-SalaDeEquipo 'SEDWSA01LC0105'; Revisar "detecta 101/05" ($d.Sala.Id -eq '101' -and $d.Numero -eq '05')
$d = Get-SalaDeEquipo 'SEDWSB00LC0212'; Revisar "detecta 102/12" ($d.Sala.Id -eq '102' -and $d.Numero -eq '12')
Revisar "nombre ajeno = ninguna sala" ($null -eq (Get-SalaDeEquipo 'DESKTOP-ABC123'))
Revisar "numero 00 valido en 101 (profesor)" (Test-NumeroValido $s1 '00')
Revisar "numero 31 invalido en 101" (-not (Test-NumeroValido $s1 '31'))
Revisar "numero 00 invalido en 102" (-not (Test-NumeroValido $s2 '00'))
Revisar "Nombre-Equipo 101 + 7 = SEDWSA01LC0107" ((Nombre-Equipo $s1 '7') -eq 'SEDWSA01LC0107')
Revisar "00 es profesor en 101" (Test-EsProfesor $s1 '00')
$c = Split-Cuenta 'EJEMPLO\lab-alumno'; Revisar "cuenta de dominio" ($c.Dominio -eq 'EJEMPLO' -and $c.Usuario -eq 'lab-alumno' -and -not $c.Local)
$c = Split-Cuenta '.\alumno'; Revisar "cuenta local -> dominio = equipo" ($c.Local -and $c.Dominio -eq $env:COMPUTERNAME)
Revisar "clave de cuenta desde secretos" ((Get-ClaveCuenta 'EJEMPLO\lab-alumno') -eq 'clave-de-lab-alumno')
Revisar "clave de red desde secretos" ((Get-ClaveRed 'LAB_WIFI') -eq 'clave-del-wifi')
Revisar "2 claves de Office" (@(Get-ClavesOffice $s1).Count -eq 2)
$prog = Get-Programa 'visor-ejemplo'; Revisar "programa visor con 7 acciones" ($prog.Acciones.Count -eq 7)

Write-Host "`n== Comprobar-Pendrive (salida real) =="
$script:Errores = 0; $script:Avisos = 0
Comprobar-Pendrive
$erroresComprobar = $script:Errores
Revisar "Comprobar marca errores esperados (NetSupport/Office del ejemplo)" ($erroresComprobar -ge 2)

Write-Host "`n== Comodines y acciones =="
$script:Errores = 0
$ctx = Nuevo-Contexto $s1 '05' $false; $ctx.NOMBRE = 'SEDWSA01LC0105'; $ctx.PROGRAMA = $prog.Dir
$tmp = Join-Path $Dest 'destino'
Ejecutar-Accion ([pscustomobject]@{ tipo = 'plantilla'; origen = 'equipo.plantilla.ini'; destino = "$tmp\equipo.ini" }) $prog $s1 $ctx
$txt = Get-Content "$tmp\equipo.ini" -Raw
Revisar "plantilla reemplaza {NOMBRE} {EQUIPO} {SALA_NOMBRE} {TECNICO}" ($txt -match 'Nombre=SEDWSA01LC0105' -and $txt -match 'Numero=05' -and $txt -match 'SalaNombre=Laboratorio 101' -and $txt -match 'Tecnico=Ana P')
Ejecutar-Accion ([pscustomobject]@{ tipo = 'copiar-por-sala'; archivo = 'config.ini'; destino = "$tmp\sala\config.ini" }) $prog $s1 $ctx
Revisar "copiar-por-sala" ((Get-Content "$tmp\sala\config.ini" -Raw) -match 'LAB101')
Ejecutar-Accion ([pscustomobject]@{ tipo = 'registro'; ruta = 'HKCU:\Software\LabSetupPrueba'; nombre = 'Sala'; valor = '{SALA}-{EQUIPO}'; tipoValor = 'String' }) $prog $s1 $ctx
Revisar "registro con comodines" ((Get-ItemProperty 'HKCU:\Software\LabSetupPrueba').Sala -eq '101-05')
Remove-Item 'HKCU:\Software\LabSetupPrueba' -Recurse -Force
$err = $null; try { Ejecutar-Accion ([pscustomobject]@{ tipo = 'copiar-por-sala'; archivo = 'no-existe.ini'; destino = "$tmp\x.ini" }) $prog $s1 $ctx } catch { $err = $_.Exception.Message }
Revisar "copiar-por-sala sin archivo -> error claro" ($err -match 'no tiene archivos')
Revisar "Expandir variables de entorno" ((Expandir '%WINDIR%\{SALA}' $ctx) -eq "$env:WINDIR\101")

Write-Host "`n== Registro, reporte y envio al dashboard =="
# Dashboard falso: 1a peticion -> 201, 2a -> 409
$job = Start-Job -ArgumentList $Puerto, $Dest -ScriptBlock {
    param($puerto, $dest)
    $l = New-Object Net.HttpListener; $l.Prefixes.Add("http://localhost:$puerto/"); $l.Start()
    for ($i = 1; $i -le 2; $i++) {
        $c = $l.GetContext()
        $cuerpo = (New-Object IO.StreamReader($c.Request.InputStream, [Text.Encoding]::UTF8)).ReadToEnd()
        [IO.File]::WriteAllText("$dest\recibido_$i.json", $cuerpo)
        [IO.File]::WriteAllText("$dest\auth_$i.txt", $c.Request.Headers['Authorization'])
        $c.Response.StatusCode = $(if ($i -eq 1) { 201 } else { 409 })
        $b = [Text.Encoding]::UTF8.GetBytes($(if ($i -eq 1) { '{"resultado":"nuevo"}' } else { '{"error":"motivo de prueba"}' })); $c.Response.OutputStream.Write($b, 0, $b.Length); $c.Response.Close()
    }
    Start-Sleep 2; $l.Stop()
}
Start-Sleep 2
Iniciar-Registro
$script:Errores = 0; $script:Avisos = 0; $script:Pasos.Clear()
$script:FaseLog = 'F2'; $script:TipoEquipo = 'alumno'; Fijar-Sala $s1
Paso "Paso de prueba"; OK "todo bien"; Aviso "un aviso"
$script:EstadoModulos['netsupport'] = 'ok'; $script:EstadoProgramas['7zip'] = 'ok'
Archivar-Log $false
$rep = Get-ChildItem "$p\logs\reportes\enviados" -Filter "$($script:RunId)_r1.json" -ErrorAction SilentlyContinue
Revisar "reporte r1 enviado (201) y movido a enviados\" ([bool]$rep)
$cuerpo = Get-Content "$Dest\recibido_1.json" -Raw | ConvertFrom-Json
$bytes = [Convert]::FromBase64String($cuerpo.log)
$hash = ([BitConverter]::ToString((New-Object Security.Cryptography.SHA256Managed).ComputeHash($bytes)) -replace '-', '').ToLower()
Revisar "sha256 del log enviado = el del reporte" ($hash -eq $cuerpo.reporte.log.sha256)
Revisar "token en Authorization" ((Get-Content "$Dest\auth_1.txt" -Raw).Trim() -eq 'Bearer token-prueba')
Revisar "reporte: esquema, sala, fase, avisos, pasos" ($cuerpo.reporte.esquema -eq 'labsetup.reporte/1' -and $cuerpo.reporte.sala.id -eq '101' -and $cuerpo.reporte.fase -eq 'F2' -and $cuerpo.reporte.avisos -eq 1 -and $cuerpo.reporte.pasos[0].mensajes.Count -eq 2)
Revisar "log archivado en Sala101\instalacion" ($script:LogFinal -match '\\Sala101\\instalacion\\')
# Revision 2 (como hace Deep Freeze): el dashboard responde 409 -> rechazados\
Anotar-Log @('linea agregada') $true
Revisar "r2 rechazado (409) -> rechazados\ con motivo" ((Test-Path "$p\logs\reportes\rechazados\$($script:RunId)_r2.json") -and (Get-Content "$p\logs\reportes\rechazados\$($script:RunId)_r2.motivo.txt" -Raw) -match 'motivo de prueba')
Revisar "log movido a errores\ por Anotar-Log" ($script:LogFinal -match '\\errores\\')
Receive-Job $job -Wait -AutoRemoveJob | Out-Null

Write-Host "`n== Corte detectado en la ejecucion siguiente (sin dashboard) =="
$script:Cfg.Dashboard.Url = ''
Iniciar-Registro
$script:FaseLog = 'F1'; Fijar-Sala $s2; $script:NombreNuevo = 'SEDWSB00LC0203'; Paso "Renombrando a SEDWSB00LC0203"
try { Stop-Transcript | Out-Null } catch {}
$runCortado = $script:RunId
Start-Sleep 2; Iniciar-Registro     # "siguiente ejecucion" en el mismo PC
Revisar-Corte
$cort = Get-ChildItem "$p\logs\Sala102\errores" -Filter '*_F1_CORTADO.log' -ErrorAction SilentlyContinue
Revisar "registro cortado en Sala102\errores\ con _F1_CORTADO" ([bool]$cort)
$rc = Get-Content "$p\logs\reportes\${runCortado}_r1.json" -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
Revisar "reporte 'cortado' pendiente con el paso donde se corto" ($rc.resultado -eq 'cortado' -and $rc.equipo -eq 'SEDWSB00LC0203' -and $rc.pasos[0].paso -match 'Renombrando')
Cancelar-Registro
$csv = Get-Content "$p\logs\resumen.csv"
Revisar "resumen.csv con encabezado y 2 filas (F2 y el corte)" ($csv.Count -eq 3)

Write-Host "`n== Corte con el registro ocupado (antivirus) =="
Iniciar-Registro
$script:FaseLog = 'F2'; Fijar-Sala $s1; Paso "NetSupport School"
try { Stop-Transcript | Out-Null } catch {}
$runOcupado = $script:RunId
$ocupado = [IO.File]::Open($script:LogActual, 'Open', 'Read', 'None')
Start-Sleep 2; Iniciar-Registro
try { Revisar-Corte } finally { $ocupado.Close() }
$ro = Get-Content "$p\logs\reportes\${runOcupado}_r1.json" -Raw -ErrorAction SilentlyContinue | ConvertFrom-Json
Revisar "el corte se reporta aunque no se pueda leer su registro" ($ro.resultado -eq 'cortado' -and $ro.pasos[0].paso -eq 'NetSupport School' -and (Get-Content "$p\logs\Sala101\errores\$($ro.log.archivo)" -Raw) -match 'no se pudo leer')
Cancelar-Registro

Write-Host "`n== NetSupport: .ini de una sala nueva (con un CKSINI de imitacion) =="
# Imita a CKSINI.exe: pone en la primera linea de cada .ini un checksum del resto. $sal cambia el calculo, como otra version.
function Nuevo-CKSINI([string]$ruta, [string]$sal) {
    $cs = 'using System;using System.IO;class P{static void Main(){foreach(var n in new[]{"client32u.ini","client32.ini"}){if(!File.Exists(n))continue;var l=File.ReadAllLines(n);uint h=2166136261;' +
          'foreach(var c in "SAL"+string.Join("\n",l,1,l.Length-1))h=(h^c)*16777619;l[0]="0x"+h.ToString("x8");File.WriteAllLines(n,l);}}}'
    Remove-Item $ruta -Force -ErrorAction SilentlyContinue
    Add-Type -TypeDefinition $cs.Replace('SAL', $sal) -OutputAssembly $ruta -OutputType ConsoleApplication
}
$nss = Join-Path $p 'programas\netsupport'; New-Item -ItemType Directory -Force $nss | Out-Null
Nuevo-CKSINI "$nss\CKSINI.exe" 'v14'
$taller = Join-Path $Dest 'taller-ini'; New-Item -ItemType Directory -Force $taller | Out-Null
foreach ($n in 'client32u.ini', 'client32.ini') { [IO.File]::WriteAllLines("$taller\$n", [string[]]('0x00000000', '[Client]', "Archivo=$n", 'RoomSpec=LAB209', 'Fin=1')) }
Copy-Item "$nss\CKSINI.exe" $taller; Start-Process "$taller\CKSINI.exe" -WorkingDirectory $taller -Wait -WindowStyle Hidden
foreach ($n in 'client32u.ini', 'client32.ini') { Copy-Item "$taller\$n" "$nss\plantilla-$n" -Force }
$deSala = Join-Path $s1.Dir 'archivos\netsupport'; Remove-Item $deSala -Recurse -Force -ErrorAction SilentlyContinue
$script:Errores = 0
$g = Generar-IniNetSupport $s1
$ini = [IO.File]::ReadAllLines("$deSala\client32u.ini")
Revisar "genera los dos .ini y quedan en el pendrive" ($g.Count -eq 2 -and (Test-Path "$deSala\client32.ini") -and $script:Errores -eq 0)
Revisar "con la sala correcta, su checksum y el resto igual" ($ini -contains 'RoomSpec=LAB101' -and $ini -contains 'Fin=1' -and $ini[0] -ne '0x00000000' -and $ini[0] -ne [IO.File]::ReadAllLines("$nss\plantilla-client32u.ini")[0])
# Con un CKSINI de otra version el checksum no calza: no se usa
Remove-Item $deSala -Recurse -Force; Nuevo-CKSINI "$nss\CKSINI.exe" 'v99'
$g = Generar-IniNetSupport $s1
Revisar "CKSINI de otra version: avisa y no genera nada" ($g.Count -eq 0 -and $script:Errores -eq 1 -and -not (Test-Path $deSala))
Nuevo-CKSINI "$nss\CKSINI.exe" 'v14'
$l = [IO.File]::ReadAllLines("$nss\plantilla-client32.ini"); $l[0] = '0x12345678'; [IO.File]::WriteAllLines("$nss\plantilla-client32.ini", $l)
$script:Errores = 0; $g = Generar-IniNetSupport $s1
Revisar "client32.ini no calza: sigue solo con client32u.ini" ($g.Count -eq 1 -and $g['client32u.ini'] -and $script:Errores -eq 0)

Write-Host "`n== Quien configura el equipo =="
$leerAntes = ${function:Read-Host}
$script:DirCurso = "$p\logs\_en_curso"; $nota = "$script:DirCurso\otra_persona.txt"; Remove-Item $nota -Force -ErrorAction SilentlyContinue
function Responder([string[]]$r) { $script:Respuestas = New-Object Collections.Generic.Queue[string]; $r | ForEach-Object { $script:Respuestas.Enqueue($_) }; Elegir-Operador | Out-Null; $script:Cfg.Tecnico }
$script:Preguntas = @()
function Read-Host { param($t) $script:Preguntas += [string]$t; if ($script:Respuestas.Count) { $script:Respuestas.Dequeue() } else { throw "pregunto de mas: $t" } }
Revisar "la lista va en orden alfabetico" ((@($script:Cfg.Operadores) -join ',') -eq "$($script:Cfg.Dueno),Beto Soto")
Revisar "Enter solo no elige a nadie: vuelve a preguntar" ((Responder '', '', '1') -eq $script:Cfg.Dueno -and $script:Preguntas.Count -eq 3)
Revisar "no propone ningun nombre, tampoco el ultimo elegido" ((Responder '2') -eq 'Beto Soto' -and (Responder '', '1') -eq $script:Cfg.Dueno -and -not ($script:Preguntas -match 'Enter|Beto|Ana'))
Revisar "por parte del nombre, y corrige lo que no calza" ((Responder '9', 'zzz', 'soto') -eq 'Beto Soto')
Revisar "otra persona: exige un nombre y queda en la lista ese dia" ((Responder '0', '1', '0', 'Carla Diaz') -eq 'Carla Diaz' -and (Responder '3') -eq 'Carla Diaz')
(Get-Item $nota).LastWriteTime = (Get-Date).AddHours(-13)
Revisar "al dia siguiente ya no esta" ((Responder '3', '2') -eq 'Beto Soto')
$script:Cfg.Tecnico = 'Carla Diaz'
$rq = Nuevo-Reporte -RunId x -Revision 1 -Equipo PC1 -Fase F1 -Resultado ok
Revisar "el reporte lleva a quien configuro y de quien es el pendrive" ($rq.tecnico -eq 'Carla Diaz' -and $rq.pendriveDe -eq $script:Cfg.Dueno)
$script:Cfg.Tecnico = $script:Cfg.Dueno; Remove-Item $nota -Force; Set-Item function:Read-Host $leerAntes

Write-Host "`n== Archivos que el navegador no puede escribir (config\aparte.zip) =="
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
function Nuevo-Aparte($archivos) {
    Remove-Item "$p\config\aparte.zip" -Force -ErrorAction SilentlyContinue
    $z = [IO.Compression.ZipFile]::Open("$p\config\aparte.zip", 'Create')
    foreach ($k in $archivos.Keys) { $w = New-Object IO.StreamWriter ($z.CreateEntry($k).Open()); $w.Write($archivos[$k]); $w.Dispose() }
    $z.Dispose()
}
$pa = "$p\programas\visor-aparte"
Nuevo-Aparte ([ordered]@{ 'programas/visor-aparte/uno.ini' = 'uno'; 'programas/visor-aparte/sub/dos.dll' = 'dos' })
Completar-Pendrive $p
Revisar "pone cada archivo en su lugar" ([IO.File]::ReadAllText("$pa\uno.ini") -eq 'uno' -and [IO.File]::ReadAllText("$pa\sub\dos.dll") -eq 'dos')
$hora = (Get-Item "$pa\uno.ini").LastWriteTimeUtc.AddDays(-1); (Get-Item "$pa\uno.ini").LastWriteTimeUtc = $hora
Remove-Item "$pa\sub" -Recurse -Force
Completar-Pendrive $p
Revisar "la segunda vez solo repone lo que falta" ((Get-Item "$pa\uno.ini").LastWriteTimeUtc -eq $hora -and (Test-Path "$pa\sub\dos.dll"))
Nuevo-Aparte @{ 'programas/visor-aparte/uno.ini' = 'UNO' }
Completar-Pendrive $p
Revisar "con otro .zip: actualiza y quita lo que ya no va" ([IO.File]::ReadAllText("$pa\uno.ini") -ceq 'UNO' -and -not (Test-Path "$pa\sub\dos.dll"))
Nuevo-Aparte @{ '../fuera.ini' = 'x' }
$err = $null; try { Completar-Pendrive $p } catch { $err = $_.Exception.Message }
Revisar "no escribe fuera de LabSetup" ($err -match 'no corresponde' -and -not (Test-Path (Join-Path (Split-Path $p -Parent) 'fuera.ini')))
Remove-Item "$p\config\aparte.*" -Force
Completar-Pendrive $p
Revisar "sin aparte.zip no hace nada" (-not (Test-Path "$p\config\aparte.txt"))

Write-Host "`nRESULTADO: $(if ($script:Fallos) { "$script:Fallos prueba(s) FALLARON" } else { 'todas las pruebas pasaron' })" -ForegroundColor $(if ($script:Fallos) { 'Red' } else { 'Green' })



exit $(if ($script:Fallos) { 1 } else { 0 })
