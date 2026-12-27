# Imitaciones para tools\simular-sala.ps1: sustituyen todo lo que tocaria el equipo (nombre, dominio, instaladores,
# servicios, reinicio). El estado del PC simulado vive en la carpeta $env:SIM_PC y el escenario en $env:SIM_ESC.
# Se cargan despues de los modulos del motor: una funcion tiene prioridad sobre el comando del mismo nombre.
$SIM = $env:SIM_PC; $ESC = $env:SIM_ESC
New-Item -ItemType Directory -Force "$SIM\PF\Microsoft Office\Office16", "$SIM\PF86" | Out-Null
[IO.File]::WriteAllText("$SIM\PF\Microsoft Office\Office16\OSPP.VBS", '')
$env:ProgramFiles = "$SIM\PF"; ${env:ProgramFiles(x86)} = "$SIM\PF86"
$NSS = "$SIM\PF86\NetSupport\NetSupport School"
function Clear-Host {}
function Start-Sleep {}
function Restart-Computer { "reinicio" | Add-Content "$SIM\acciones.txt" }
function Rename-Computer { param($NewName) "renombrar $NewName" | Add-Content "$SIM\acciones.txt" }
function Remove-Computer {} ; function Set-Date {} ; function Set-Service {} ; function Start-Service {}
function Stop-Service {} ; function Stop-Process {} ; function Enable-NetAdapter {}
function Add-Computer {
    param($DomainName, $Credential, $Options, [switch]$Force, $OUPath, $Server)
    if ($ESC -eq 'clave-mala') { throw 'El nombre de usuario o la contrasena no son correctos.' }
    "unir $DomainName via $Server" | Add-Content "$SIM\acciones.txt"; '1' | Set-Content "$SIM\dominio.txt"
}
function Get-Credential { New-Object Management.Automation.PSCredential('EJEMPLO\tecnico', (ConvertTo-SecureString 'x' -AsPlainText -Force)) }
function Invoke-Netsh { [pscustomobject]@{ Codigo = 0; Texto = '' } }
function Test-Conectividad { $true }
function Test-NombreEnUso { $null }
function Get-DCValidos { 'dc1.ejemplo.local', 'dc2.ejemplo.local' }
function Sincronizar-Hora {}
function Test-Congelado { Test-Path "$SIM\congelado.txt" }
function Test-AgenteFaronics { Test-Path "$SIM\congelado.txt" }
function Get-ProgramasInstalados {}
function Get-ProductosOffice { 'ProPlus2024Volume', 'ProjectPro2024Volume' }
function Test-MSIOcupado { $false }
function Test-ComputerSecureChannel { $true }
function Get-Process {}
function Get-Service { [pscustomobject]@{ Name = 'WlanSvc'; Status = 'Running' } }
function Get-NetAdapter { [pscustomobject]@{ Name = 'Wi-Fi'; Status = 'Up'; NdisPhysicalMedium = 9 } }
function Get-CimInstance {
    param($ClassName, $Filter)
    switch ($ClassName) {
        'Win32_BIOS' { [pscustomobject]@{ SerialNumber = $env:SIM_SERIE } }
        'Win32_ComputerSystem' { $d = Test-Path "$SIM\dominio.txt"; [pscustomobject]@{ PartOfDomain = $d; Domain = $(if ($d) { 'ejemplo.local' } else { 'WORKGROUP' }); UserName = $env:SIM_SESION } }
        'Win32_Service' { if (Test-Path "$NSS\client32.exe") { [pscustomobject]@{ Name = 'Client32'; PathName = "$NSS\client32.exe"; StartMode = 'Auto'; State = $(if (Test-Congelado) { 'Running' } else { 'Stopped' }) } } }
    }
}
function Get-ItemProperty {
    [CmdletBinding()] param([Parameter(Position = 0)][string[]]$Path, [string]$Name)
    if ($Path -match 'Winlogon') { $u = $env:SIM_SESION -split '\\'; return [pscustomobject]@{ AutoAdminLogon = '1'; DefaultDomainName = $u[0]; DefaultUserName = $u[1] } }
    Microsoft.PowerShell.Management\Get-ItemProperty @PSBoundParameters
}
function cscript {
    $a = $args -join ' '
    if ($a -match '/inpkey:(\S+)') {
        if ($ESC -eq 'office' -and $Matches[1] -like '*BBBBB') { 'ERROR CODE: 0xC004F069'; 'Product key installation unsuccessful' } else { '<Product key installation successful>' }
    } elseif ($a -match '/dstatus') {
        foreach ($p in @('Office24ProPlus2024VL_MAK_AE', 'AAAAA'), @('Office24ProjectPro2024VL_MAK_AE', 'BBBBB')) {
            if ($ESC -eq 'office' -and $p[1] -eq 'BBBBB') { continue }
            '---------------------------------------'; "LICENSE NAME: Office 24, $($p[0])"; 'LICENSE STATUS:  ---LICENSED---'; "Last 5 characters of installed product key: $($p[1])"
        }
    }
}
$script:IntentoDF = 0
function Start-Process {
    param([Parameter(Position = 0)]$FilePath, $ArgumentList, [switch]$Wait, [switch]$PassThru, $WindowStyle, $WorkingDirectory, $Verb)
    $n = Split-Path $FilePath -Leaf
    "proceso $n" | Add-Content "$SIM\acciones.txt"
    if ($n -like '7z*') { New-Item -ItemType File -Force "$SIM\PF\7-Zip\7z.exe" | Out-Null }
    if ($n -eq 'Setup.exe') {
        if ($ESC -eq 'corte') { [Diagnostics.Process]::GetCurrentProcess().Kill() }
        if ($ESC -eq 'inesperado') { throw 'No se puede iniciar: credenciales no validas' }
        New-Item -ItemType File -Force "$NSS\client32.exe" | Out-Null
    }
    if ($n -like 'DFCloud*') { $script:IntentoDF++; if ($ESC -ne 'df-falla' -and ($ESC -ne 'df-reintento' -or $script:IntentoDF -ge 2)) { '1' | Set-Content "$SIM\congelado.txt" } }
    $o = [pscustomobject]@{ ExitCode = 0 }; $o | Add-Member ScriptMethod WaitForExit { $true }
    if ($PassThru) { $o }
}
function Read-Host {
    param([Parameter(Position = 0)]$Prompt, [switch]$AsSecureString)
    if ($AsSecureString) { return (ConvertTo-SecureString 'x' -AsPlainText -Force) }
    $r = switch -Regex ([string]$Prompt) { '^\s*Opcion' { $env:SIM_FASE } '\(S/N\)' { 'S' } '^Sala' { $env:SIM_SALA } '^Numero' { $env:SIM_NUM } '^Escribe tu numero' { if ($env:SIM_FASE -eq '3') { '2' } else { '1' } } default { '' } }
    Write-Host "$Prompt : $r"; return [string]$r
}
# Ninguna orden real puede quedar sin imitar
foreach ($c in 'Restart-Computer','Rename-Computer','Add-Computer','Remove-Computer','Start-Process','Set-Date','Set-Service','Start-Service','Stop-Service','Stop-Process','Enable-NetAdapter','Invoke-Netsh','cscript') {
    if ((Get-Command $c).CommandType -ne 'Function') { "IMITACION FALTANTE: $c"; [Environment]::Exit(9) }
}
