# DeepFreeze.ps1 - instalador de Deep Freeze (Cloud Agent) de la sala, siempre el ultimo paso: si todo va
# bien, el agente reinicia el equipo y el motor muere ahi. Por eso el registro se archiva ANTES de lanzarlo
# y el resultado se anota despues (nueva revision del reporte).

function Test-Congelado {
    # Deep Freeze instalado y congelado = todo lo que se configure se pierde al reiniciar (DFC exit 1)
    $dfc = @("$env:WINDIR\SysWOW64\DFC.exe", "$env:WINDIR\System32\DFC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $dfc) { return $false }
    $p = Start-Process $dfc -ArgumentList "get /ISFROZEN" -Wait -PassThru -WindowStyle Hidden
    return $p.ExitCode -eq 1
}

function Test-AgenteFaronics {
    # El agente deja carpeta en ProgramData, una entrada en Programas o un servicio de Faronics
    if (Test-Path "$env:ProgramData\Faronics") { return $true }
    if (Get-ProgramasInstalados | Where-Object DisplayName -match 'Faronics|Deep ?Freeze|Cloud Agent') { return $true }
    return [bool](Get-CimInstance Win32_Service | Where-Object { $_.PathName -match 'Faronics' })
}

function Instalar-DeepFreeze($sala) {
    $exe = $sala.DeepFreeze.Instalador
    $antes = $script:Errores   # los intentos fallidos cuentan como un solo error, y ninguno si al final queda instalado
    for ($intento = 1; $intento -le 3; $intento++) {
        $hora = Get-Date -Format 'HH:mm:ss'
        Write-Host "  Intento $intento ($hora): ejecutando $(Split-Path $exe -Leaf)..."
        $p = Start-Process $exe -Wait -PassThru
        $codigo = $p.ExitCode

        $ok = $false
        for ($i = 0; $i -lt 10 -and -not $ok; $i++) { Start-Sleep -Seconds 3; $ok = Test-AgenteFaronics }

        if ($ok) {
            Write-Host "  [OK] Deep Freeze instalado (codigo $codigo). Se descarga y reinicia el equipo solo; puede tardar unos minutos." -ForegroundColor Green
            $script:EstadoModulos['deepfreeze'] = 'ok'
            $script:Errores = $antes
            if ($intento -gt 1) {
                $script:Avisos++
                $script:Pasos[$script:Pasos.Count - 1].estado = 'aviso'
            }
            Anotar-Paso 'ok' "Deep Freeze instalado en el intento $intento"
            Anotar-Log @("", "  [OK] ($hora) Deep Freeze instalado en el intento $intento (codigo $codigo)") $false
            Write-Host "`nSi el equipo no se reinicia solo en 10 minutos, reinicialo manualmente." -ForegroundColor Yellow
            return
        }

        Write-Host ""
        Write-Host "  [ERROR] Deep Freeze NO quedo instalado (intento $intento, codigo de salida $codigo)." -ForegroundColor Red
        Write-Host "          No hay rastro de Faronics en el equipo: el instalador fallo antes de instalar." -ForegroundColor Red
        Write-Host "          Causas probables: bloqueo del antivirus o falla momentanea con la nube de Faronics." -ForegroundColor Yellow
        Write-Host "          Si el instalador mostro un mensaje, sacale una foto." -ForegroundColor Yellow
        $script:Errores = $antes + 1
        Anotar-Paso 'error' "Deep Freeze NO quedo instalado (intento $intento, codigo de salida $codigo): antivirus o falla con la nube de Faronics"
        $script:EstadoModulos['deepfreeze'] = 'error'
        Anotar-Log @("", "  [ERROR] ($hora) Deep Freeze NO instalado - intento $intento, codigo de salida $codigo") $true

        if ($intento -lt 3 -and (Confirmar "Reintentar la instalacion de Deep Freeze?")) { continue }
        break
    }
    Write-Host ""
    Write-Host "  Deep Freeze NO quedo instalado. El resto de la configuracion esta completa." -ForegroundColor Red
    Write-Host "  Para reintentar despues: clic derecho en $exe -> Ejecutar como administrador." -ForegroundColor Yellow
    Write-Host "  Si falla siempre en este equipo, pide al administrador del antivirus revisar bloqueos a esa hora." -ForegroundColor Yellow
    if ($script:LogFinal) { Write-Host "  Registro: $script:LogFinal" -ForegroundColor DarkGray }
    Read-Host "`nPresiona Enter para cerrar"
    exit 1
}

function Verificar-DeepFreeze($sala, [bool]$profesor, [bool]$congelado) {
    $debe = $sala.DeepFreeze.Activo -and (-not $profesor -or $sala.DeepFreeze.EnProfesor)
    $agente = Test-AgenteFaronics
    if (-not $debe) {
        if ($agente) { Aviso "Este equipo tiene Deep Freeze, pero la sala dice que $(if ($profesor) { 'el PC del profesor' } else { 'sus equipos' }) van SIN Deep Freeze" }
        else { OK "Sin Deep Freeze (correcto para esta sala/equipo)" }
    } elseif ($congelado) { OK "Deep Freeze CONGELADO" }
    elseif ($agente)      { Aviso "Deep Freeze instalado pero el equipo NO esta congelado (descongelado a proposito?)" }
    else                  { Falla "Deep Freeze NO esta instalado: ejecuta $($sala.DeepFreeze.Instalador) como administrador" }
}
