Add-Type -AssemblyName System.Drawing
$root = Split-Path $PSScriptRoot
$sizes = 16, 20, 24, 32, 48, 64, 128, 256

function New-RoundedPath([single]$x, [single]$y, [single]$width, [single]$height, [single]$radius) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $side = $radius * 2
    $path.AddArc($x, $y, $side, $side, 180, 90)
    $path.AddArc($x + $width - $side, $y, $side, $side, 270, 90)
    $path.AddArc($x + $width - $side, $y + $height - $side, $side, $side, 0, 90)
    $path.AddArc($x, $y + $height - $side, $side, $side, 90, 90)
    $path.CloseFigure()
    $path
}

$images = foreach ($size in $sizes) {
    $bitmap = New-Object System.Drawing.Bitmap $size, $size
    $canvas = [System.Drawing.Graphics]::FromImage($bitmap)
    $canvas.SmoothingMode = 'AntiAlias'
    $canvas.PixelOffsetMode = 'HighQuality'
    $ink = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(232, 232, 234))
    $dim = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(139, 139, 149))
    $paper = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(12, 12, 14))
    $canvas.FillPath($paper, (New-RoundedPath 0 0 $size $size ($size * 0.22)))
    $corner = $size * 0.05
    $canvas.FillPath($ink, (New-RoundedPath ($size * 0.2) ($size * 0.24) ($size * 0.36) ($size * 0.52) $corner))
    $canvas.FillPath($dim, (New-RoundedPath ($size * 0.62) ($size * 0.24) ($size * 0.18) ($size * 0.23) $corner))
    $canvas.FillPath($dim, (New-RoundedPath ($size * 0.62) ($size * 0.53) ($size * 0.18) ($size * 0.23) $corner))
    $canvas.Dispose()
    $stream = New-Object System.IO.MemoryStream
    $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
    , $stream.ToArray()
}

$file = New-Object System.IO.MemoryStream
$writer = New-Object System.IO.BinaryWriter $file
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($index = 0; $index -lt $sizes.Count; $index++) {
    $side = [byte]($sizes[$index] % 256)
    $writer.Write($side)
    $writer.Write($side)
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]$images[$index].Length)
    $writer.Write([uint32]$offset)
    $offset += $images[$index].Length
}
foreach ($image in $images) { $writer.Write([byte[]]$image) }
[System.IO.File]::WriteAllBytes((Join-Path $root 'agent\assets\slate.ico'), $file.ToArray())
