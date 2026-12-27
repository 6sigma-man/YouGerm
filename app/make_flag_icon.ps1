# 生成德国国旗样式应用图标母图（1024x1024 圆角方形，黑/红/金三横条，透明外角）
# 用法：powershell -File make_flag_icon.ps1   → 输出 src-tauri/icons/source_german_flag.png
Add-Type -AssemblyName System.Drawing

$size = 1024
$bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.Clear([System.Drawing.Color]::Transparent)

# 圆角矩形轮廓（留 24px 边距，圆角半径 180）
$rect = New-Object System.Drawing.Rectangle(24, 24, ($size - 48), ($size - 48))
$r = 180
$path = New-Object System.Drawing.Drawing2D.GraphicsPath
$path.AddArc($rect.X, $rect.Y, $r, $r, 180, 90)
$path.AddArc(($rect.X + $rect.Width - $r), $rect.Y, $r, $r, 270, 90)
$path.AddArc(($rect.X + $rect.Width - $r), ($rect.Y + $rect.Height - $r), $r, $r, 0, 90)
$path.AddArc($rect.X, ($rect.Y + $rect.Height - $r), $r, $r, 90, 90)
$path.CloseFigure()

# 裁剪到圆角内，填三条：黑 #000000 / 红 #DD0000 / 金 #FFCE00
$g.SetClip($path)
$stripe = [int](($rect.Height + 2) / 3)
$colors = @(
    [System.Drawing.Color]::FromArgb(255, 0, 0, 0),
    [System.Drawing.Color]::FromArgb(255, 221, 0, 0),
    [System.Drawing.Color]::FromArgb(255, 255, 206, 0)
)
for ($i = 0; $i -lt 3; $i++) {
    $b = New-Object System.Drawing.SolidBrush($colors[$i])
    $g.FillRectangle($b, $rect.X, ($rect.Y + $i * $stripe), $rect.Width, ($stripe + 2))
    $b.Dispose()
}
$g.ResetClip()

# 细描边，防止浅色背景下金色发飘
$pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(70, 0, 0, 0), 6)
$g.DrawPath($pen, $path)

$out = "E:\funny_project\YouGerm\app\src-tauri\icons\source_german_flag.png"
$bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose(); $path.Dispose()
Write-Host "saved $out"
