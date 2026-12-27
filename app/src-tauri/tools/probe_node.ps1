# 走代理、放宽超时的单文件验证(避免交互)
$ErrorActionPreference = 'Continue'
$aria = 'C:\Users\87115\AppData\Local\Microsoft\WinGet\Packages\aria2.aria2_Microsoft.Winget.Source_8wekyb3d8bbwe\aria2-1.37.0-win-64bit-build1\aria2c.exe'
$dir = 'e:\funny_project\YouGerm\app\src-tauri\tools\_dl\probe'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Remove-Item (Join-Path $dir 'ua_test2.ogg') -ErrorAction SilentlyContinue
& $aria --all-proxy='http://127.0.0.1:7897' `
    --user-agent='YouGerm-VoicePack-Builder/1.0 (offline German pronunciation pack; local build)' `
    --max-tries=2 --connect-timeout=60 --timeout=120 --retry-wait=5 `
    --dir=$dir --out='ua_test2.ogg' `
    'https://commons.wikimedia.org/wiki/Special:FilePath/De-geschlossen.ogg'
Write-Output ('EXIT=' + $LASTEXITCODE)
Get-ChildItem (Join-Path $dir 'ua_test2.ogg') -ErrorAction SilentlyContinue | Select-Object Name,Length
