$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$base = 'e:\funny_project\YouGerm\app\src-tauri'
$voices = Join-Path $base 'resources/voices'
$probe = Join-Path $base 'tools/_dl/probe'
New-Item -ItemType Directory -Force -Path $probe | Out-Null

foreach ($e in 'piper','native') {
    $files = Get-ChildItem (Join-Path $voices $e) -File -ErrorAction SilentlyContinue
    $sum = ($files | Measure-Object Length -Sum).Sum
    Write-Output ("{0}: {1:N1} MB ({2} 文件)" -f $e, ($sum/1MB), $files.Count)
}
$bdb = (Get-Item (Join-Path $base 'resources/base.db')).Length
Write-Output ("base.db: {0:N2} MB" -f ($bdb/1MB))

# 抽样 120 个 piper wav,zip Optimal 压缩,测真实压缩比
$src = Get-ChildItem (Join-Path $voices 'piper') -Filter *.wav | Get-Random -Count 120
$raw = ($src | Measure-Object Length -Sum).Sum
$tmp = Join-Path $probe 'zipratio.zip'
Remove-Item $tmp -ErrorAction SilentlyContinue
$z = [System.IO.Compression.ZipFile]::Open($tmp,'Create')
foreach ($f in $src) {
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z, $f.FullName, $f.Name, [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
}
$z.Dispose()
$cmp = (Get-Item $tmp).Length
Write-Output ("抽样: 原始 {0:N1} MB -> 压缩 {1:N1} MB, 压缩后保留 {2:N0}%" -f ($raw/1MB), ($cmp/1MB), (100.0*$cmp/$raw))
$voicesRaw = (Get-ChildItem (Join-Path $voices 'piper') -File | Measure-Object Length -Sum).Sum
Write-Output ("外推: 全部 piper {0:N1} MB -> zip 后约 {1:N1} MB" -f ($voicesRaw/1MB), ($voicesRaw * $cmp / $raw / 1MB))
Remove-Item $tmp -ErrorAction SilentlyContinue
