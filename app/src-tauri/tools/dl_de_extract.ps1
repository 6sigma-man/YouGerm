# 后台下载 kaikki 德语提取 de-extract.jsonl.gz(294MB),走系统代理+断点续传
$ErrorActionPreference = 'Continue'
$aria = 'C:\Users\87115\AppData\Local\Microsoft\WinGet\Packages\aria2.aria2_Microsoft.Winget.Source_8wekyb3d8bbwe\aria2-1.37.0-win-64bit-build1\aria2c.exe'
$proxy = 'http://127.0.0.1:7897'
$dir = Join-Path $PSScriptRoot '_dl\kaikki'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$url = 'https://kaikki.org/dictionary/downloads/de/de-extract.jsonl.gz'
& $aria --all-proxy=$proxy --user-agent='Mozilla/5.0 YouGerm-VoicePack-Builder/1.0' `
    -c -x6 -s6 --file-allocation=none --max-tries=0 --retry-wait=15 --lowest-speed-limit=5K `
    --dir=$dir --out='de-extract.jsonl.gz' $url
Write-Output ('EXIT=' + $LASTEXITCODE)
$f = Join-Path $dir 'de-extract.jsonl.gz'
if (Test-Path $f) { Write-Output ('bytes=' + (Get-Item $f).Length) }
