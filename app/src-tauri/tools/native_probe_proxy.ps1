# 走系统代理(127.0.0.1:7897)重试单词真实调用
$ErrorActionPreference = 'Continue'
$aria = 'C:\Users\87115\AppData\Local\Microsoft\WinGet\Packages\aria2.aria2_Microsoft.Winget.Source_8wekyb3d8bbwe\aria2-1.37.0-win-64bit-build1\aria2c.exe'
$proxy = 'http://127.0.0.1:7897'
$dir = Join-Path $PSScriptRoot '_dl\probe'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$url = 'https://de.wiktionary.org/w/index.php?title=Special:ExportAudio&format=json&sprache=de&wort=Hallo'
Write-Output ("using proxy=" + $proxy)
& $aria --all-proxy=$proxy --user-agent='YouGerm-VoicePack-Builder/1.0 (one-shot offline voice pack)' `
    --timeout=30 --connect-timeout=15 --max-tries=2 --retry-wait=3 `
    --dir=$dir --out='Hallo.json' $url
Write-Output ("LASTEXITCODE=" + $LASTEXITCODE)
$f = Join-Path $dir 'Hallo.json'
if (Test-Path $f) {
    Write-Output ("bytes=" + (Get-Item $f).Length)
    Write-Output '--- content ---'
    Get-Content $f -Raw
} else {
    Write-Output 'NO FILE DOWNLOADED'
}
