# 诊断:区分 de.wiktionary「不可达」vs「慢握手」
$ErrorActionPreference = 'Continue'
Write-Output '=== TCP 443 连通性(非 API 调用) ==='
$t = Test-NetConnection -ComputerName 'de.wiktionary.org' -Port 443 -WarningAction SilentlyContinue
Write-Output ("RemoteAddress=" + $t.RemoteAddress)
Write-Output ("TcpTestSucceeded=" + $t.TcpTestSucceeded)
Write-Output '=== aria2 长超时单次(慢握手复核) ==='
$aria = 'C:\Users\87115\AppData\Local\Microsoft\WinGet\Packages\aria2.aria2_Microsoft.Winget.Source_8wekyb3d8bbwe\aria2-1.37.0-win-64bit-build1\aria2c.exe'
$dir = Join-Path $PSScriptRoot '_dl\probe'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$url = 'https://de.wiktionary.org/w/index.php?title=Special:ExportAudio&format=json&sprache=de&wort=Hallo'
& $aria --user-agent='YouGerm-VoicePack-Builder/1.0 (one-shot offline voice pack)' `
    --timeout=90 --connect-timeout=45 --max-tries=2 --retry-wait=5 `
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
