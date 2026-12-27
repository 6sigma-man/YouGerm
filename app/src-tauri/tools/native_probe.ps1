# Phase 0 单次真实调用:确认 de.wiktionary 可达 + ExportAudio 返回结构
$ErrorActionPreference = 'Continue'
$aria = 'C:\Users\87115\AppData\Local\Microsoft\WinGet\Packages\aria2.aria2_Microsoft.Winget.Source_8wekyb3d8bbwe\aria2-1.37.0-win-64bit-build1\aria2c.exe'
Write-Output ("aria2c exists: " + (Test-Path $aria))
$dir = Join-Path $PSScriptRoot '_dl\probe'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$url = 'https://de.wiktionary.org/w/index.php?title=Special:ExportAudio&format=json&sprache=de&wort=Hallo'
& $aria --user-agent='YouGerm-VoicePack-Builder/1.0 (one-shot offline voice pack)' `
    --timeout=15 --connect-timeout=10 --max-tries=1 `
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
