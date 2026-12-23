# Servidor de tools\simular-sala.ps1 en localhost. Termina cuando aparece <Base>\parar.txt.
#   /ok      responde como el dashboard (201, o 422 si el registro no calza) y guarda lo recibido
#   /access  Cloudflare Access sin token valido: redirige a un inicio de sesion que responde 200
#   /portal  filtro web de la red: responde 200 con otra pagina
param([string]$Base, [int]$Puerto)
$l = New-Object Net.HttpListener; $l.Prefixes.Add("http://localhost:$Puerto/"); $l.Start()
$fin = (Get-Date).AddMinutes(5)
$espera = $l.BeginGetContext($null, $null)
while (-not (Test-Path "$Base\parar.txt") -and (Get-Date) -lt $fin) {
    if (-not $espera.AsyncWaitHandle.WaitOne(300)) { continue }
    $c = $l.EndGetContext($espera); $espera = $l.BeginGetContext($null, $null)
    $cuerpo = (New-Object IO.StreamReader($c.Request.InputStream, [Text.Encoding]::UTF8)).ReadToEnd()
    $codigo = 200; $texto = '<html>Inicia sesion</html>'
    if ($c.Request.RawUrl -like '/access/*') { $codigo = 302; $c.Response.RedirectLocation = "http://localhost:$Puerto/login"; $texto = '' }
    elseif ($c.Request.RawUrl -eq '/ok/api/v1/reportes') {
        $v = $cuerpo | ConvertFrom-Json
        $sha = ''
        if ($v.log) { $sha = ([BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([Convert]::FromBase64String($v.log))) -replace '-', '').ToLower() }
        if ($sha -and $sha -ne $v.reporte.log.sha256) { $codigo = 422; $texto = '{"error":"El log no coincide con el reporte"}' }
        else {
            $codigo = 201; $texto = '{"resultado":"nuevo"}'
            $v.reporte | Add-Member conLog ([bool]$sha)
            [IO.File]::WriteAllText("$Base\recibidos\$($v.reporte.runId)_r$($v.reporte.revision).json", ($v.reporte | ConvertTo-Json -Depth 8))
        }
    }
    $c.Response.StatusCode = $codigo
    $b = [Text.Encoding]::UTF8.GetBytes($texto); $c.Response.OutputStream.Write($b, 0, $b.Length); $c.Response.Close()
}
$l.Stop()
