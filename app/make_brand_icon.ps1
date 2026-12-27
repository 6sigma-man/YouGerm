# Generate YouGerm brand app icon source (1024x1024 rounded square,
# dark gradient + white bold "Y" + der/die/das three-color dots)
# Usage: powershell -File make_brand_icon.ps1  ->  src-tauri/icons/source_brand_y.png
Add-Type -AssemblyName System.Drawing

$size = 1024
$bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAlias
$g.Clear([System.Drawing.Color]::Transparent)

# Rounded square outline (margin 24, radius 180, same shape as previous flag icon)
$rect = New-Object System.Drawing.Rectangle(24, 24, ($size - 48), ($size - 48))
$r = 180
$path = New-Object System.Drawing.Drawing2D.GraphicsPath
$path.AddArc($rect.X, $rect.Y, $r, $r, 180, 90)
$path.AddArc(($rect.X + $rect.Width - $r), $rect.Y, $r, $r, 270, 90)
$path.AddArc(($rect.X + $rect.Width - $r), ($rect.Y + $rect.Height - $r), $r, $r, 0, 90)
$path.AddArc($rect.X, ($rect.Y + $rect.Height - $r), $r, $r, 90, 90)
$path.CloseFigure()

# Dark slate diagonal gradient background (#334155 -> #0f172a), like BrandMark.vue
$brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
    $rect,
    [System.Drawing.Color]::FromArgb(255, 51, 65, 85),
    [System.Drawing.Color]::FromArgb(255, 15, 23, 42),
    45
)
$g.FillPath($brush, $path)
$brush.Dispose()

# White bold "Y", shifted up a bit to leave room for the three dots
$font = New-Object System.Drawing.Font("Segoe UI", 420, ([System.Drawing.FontStyle]::Bold), [System.Drawing.GraphicsUnit]::Pixel)
$sf = New-Object System.Drawing.StringFormat
$sf.Alignment = [System.Drawing.StringAlignment]::Center
$sf.LineAlignment = [System.Drawing.StringAlignment]::Center
$layout = New-Object System.Drawing.RectangleF(0, 0, $size, [single]($size * 0.84))
$gb = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
$g.DrawString("Y", $font, $gb, $layout, $sf)
$gb.Dispose(); $font.Dispose(); $sf.Dispose()

# Three article dots: der #e5484d / die #3b82f6 / das #22a06b
$d = 84
$gap = 52
$totalW = 3 * $d + 2 * $gap
$x0 = [int](($size - $totalW) / 2)
$y0 = [int]($size * 0.82) - [int]($d / 2)
$cols = @(
    [System.Drawing.Color]::FromArgb(255, 229, 72, 77),
    [System.Drawing.Color]::FromArgb(255, 59, 130, 246),
    [System.Drawing.Color]::FromArgb(255, 34, 160, 107)
)
for ($i = 0; $i -lt 3; $i++) {
    $b = New-Object System.Drawing.SolidBrush($cols[$i])
    $g.FillEllipse($b, ($x0 + $i * ($d + $gap)), $y0, $d, $d)
    $b.Dispose()
}

# Subtle dark outline so the icon does not float on light backgrounds
$pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(70, 0, 0, 0), 6)
$g.DrawPath($pen, $path)
$pen.Dispose()

$out = "E:\funny_project\YouGerm\app\src-tauri\icons\source_brand_y.png"
$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose(); $path.Dispose()
Write-Host "saved $out"
