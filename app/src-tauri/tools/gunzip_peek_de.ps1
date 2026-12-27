# 解压 de-extract.jsonl.gz → .jsonl,并抽样看真实结构(word/lang/sounds/ogg_url)
$ErrorActionPreference = 'Stop'
$src = 'e:\funny_project\YouGerm\app\src-tauri\tools\_dl\kaikki\de-extract.jsonl.gz'
$dst = 'e:\funny_project\YouGerm\app\src-tauri\tools\_dl\kaikki\de-extract.jsonl'
if (-not (Test-Path $src)) { Write-Output 'SRC MISSING'; exit 1 }
Write-Output ('gz bytes=' + (Get-Item $src).Length)
$in = [System.IO.File]::OpenRead($src)
$gz = New-Object System.IO.Compression.GzipStream($in, [System.IO.Compression.CompressionMode]::Decompress)
$out = [System.IO.File]::Create($dst)
$gz.CopyTo($out)
$out.Close(); $gz.Close(); $in.Close()
Write-Output ('jsonl bytes=' + (Get-Item $dst).Length)
Write-Output '=== first 3 lines ==='
Get-Content $dst -TotalCount 3 | ForEach-Object { Write-Output $_.Substring(0, [Math]::Min(500, $_.Length)) }
Write-Output '=== count lines containing ogg_url ==='
(Select-String -Path $dst -Pattern 'ogg_url' -SimpleMatch | Measure-Object).Count
