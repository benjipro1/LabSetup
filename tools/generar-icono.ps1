# Genera configurador\recursos\labsetup.ico (16, 24, 32, 48, 64 y 256 px): cuadrado azul redondeado con un monitor y un check.
Add-Type -AssemblyName System.Drawing
$salida = Join-Path (Split-Path $PSScriptRoot -Parent) 'configurador\recursos\labsetup.ico'
New-Item -ItemType Directory -Force (Split-Path $salida) | Out-Null
function Dibujar([int]$n) {
    $b = New-Object Drawing.Bitmap $n, $n
    $g = [Drawing.Graphics]::FromImage($b); $g.SmoothingMode = 'AntiAlias'; $g.Clear([Drawing.Color]::Transparent)
    $r = [Math]::Max(2, $n * 0.22); $p = New-Object Drawing.Drawing2D.GraphicsPath
    $w = $n - 1
    $p.AddArc(0, 0, $r, $r, 180, 90); $p.AddArc($w - $r, 0, $r, $r, 270, 90); $p.AddArc($w - $r, $w - $r, $r, $r, 0, 90); $p.AddArc(0, $w - $r, $r, $r, 90, 90); $p.CloseFigure()
    $g.FillPath((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(37, 99, 235))), $p)
    $blanco = New-Object Drawing.SolidBrush ([Drawing.Color]::White)
    # monitor
    $mx = $n * 0.2; $my = $n * 0.22; $mw = $n * 0.6; $mh = $n * 0.4
    $g.FillRectangle($blanco, [single]$mx, [single]$my, [single]$mw, [single]$mh)
    $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(37, 99, 235))), [single]($mx + $n * 0.05), [single]($my + $n * 0.05), [single]($mw - $n * 0.1), [single]($mh - $n * 0.1))
    $g.FillRectangle($blanco, [single]($n * 0.44), [single]($my + $mh), [single]($n * 0.12), [single]($n * 0.1))
    $g.FillRectangle($blanco, [single]($n * 0.32), [single]($my + $mh + $n * 0.1), [single]($n * 0.36), [single]([Math]::Max(1, $n * 0.06)))
    # check
    $pen = New-Object Drawing.Pen ([Drawing.Color]::FromArgb(134, 239, 172)), ([single][Math]::Max(1.5, $n * 0.07))
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
    $g.DrawLines($pen, [Drawing.PointF[]]@((New-Object Drawing.PointF ($n * 0.36), ($n * 0.42)), (New-Object Drawing.PointF ($n * 0.46), ($n * 0.51)), (New-Object Drawing.PointF ($n * 0.64), ($n * 0.32))))
    $g.Dispose()
    $ms = New-Object IO.MemoryStream; $b.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
    return ,$ms.ToArray()
}
$tamanos = 16, 24, 32, 48, 64, 256
$imgs = foreach ($t in $tamanos) { ,(Dibujar $t) }
$ms = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $ms
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$tamanos.Count)
$offset = 6 + 16 * $tamanos.Count
for ($i = 0; $i -lt $tamanos.Count; $i++) {
    $t = $tamanos[$i]; $d = $imgs[$i]
    $w.Write([byte]($t % 256)); $w.Write([byte]($t % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$d.Length); $w.Write([uint32]$offset); $offset += $d.Length
}
foreach ($d in $imgs) { $w.Write($d) }
[IO.File]::WriteAllBytes($salida, $ms.ToArray())
"Icono: $salida ($((Get-Item $salida).Length) bytes)"
