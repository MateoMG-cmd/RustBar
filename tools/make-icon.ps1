# Dibuja el icono de RustBar (mitad barra, mitad logo de Rust) en app/assets/rustbar.ico.
Add-Type -AssemblyName System.Drawing
$root = Split-Path $PSScriptRoot
$logo = [Drawing.Image]::FromFile("$root\app\assets\rust-logo.png")
function Argb($hex) { [Drawing.ColorTranslator]::FromHtml($hex) }
function Rounded($x, $y, $w, $h, $r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90); $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90); $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure(); $p
}
function Draw($size) {
    $bitmap = New-Object Drawing.Bitmap $size, $size
    $g = [Drawing.Graphics]::FromImage($bitmap)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($size / 256, $size / 256)
    # Sin fondo. Izquierda: una barra con tres puntos. Derecha: media rueda del
    # logo de Rust, en naranja para que se vea sobre barras oscuras y claras.
    $g.FillPath((New-Object Drawing.SolidBrush (Argb "#1E90F0")), (Rounded 22 8 96 240 48))
    foreach ($y in 40, 100, 160) { $g.FillEllipse((New-Object Drawing.SolidBrush (Argb "#FFFFFF")), 42, $y, 56, 56) }
    $orange = New-Object Drawing.Imaging.ColorMatrix
    $orange.Matrix00 = 0; $orange.Matrix11 = 0; $orange.Matrix22 = 0
    $orange.Matrix40 = 0.93; $orange.Matrix41 = 0.39; $orange.Matrix42 = 0.13
    $paint = New-Object Drawing.Imaging.ImageAttributes
    $paint.SetColorMatrix($orange)
    $g.InterpolationMode = 'HighQualityBicubic'
    $g.SetClip((New-Object Drawing.Rectangle 133, 0, 123, 256))
    $g.DrawImage($logo, (New-Object Drawing.Rectangle 7, 7, 242, 242), 0, 0, $logo.Width, $logo.Height, [Drawing.GraphicsUnit]::Pixel, $paint)
    $g.Dispose(); $bitmap
}
$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = foreach ($size in $sizes) {
    $b = Draw $size; $m = New-Object IO.MemoryStream
    $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
    if ($size -eq 256) { $b.Save("$root\app\assets\rustbar.png") }
    , $m.ToArray()
}
$out = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $w.Write([byte]($sizes[$i] % 256)); $w.Write([byte]($sizes[$i] % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($image in $images) { $w.Write($image) }
[IO.File]::WriteAllBytes("$root\app\assets\rustbar.ico", $out.ToArray())
"$([math]::Round($out.Length/1KB)) KB"
