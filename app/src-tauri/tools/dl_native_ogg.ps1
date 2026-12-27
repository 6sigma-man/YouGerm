# aria2 走代理批量下载 kaikki 命中的德语真人 ogg → resources/voices/native
$ErrorActionPreference = 'Continue'
$aria = 'C:\Users\87115\AppData\Local\Microsoft\WinGet\Packages\aria2.aria2_Microsoft.Winget.Source_8wekyb3d8bbwe\aria2-1.37.0-win-64bit-build1\aria2c.exe'
Set-Location 'e:\funny_project\YouGerm\app\src-tauri'
New-Item -ItemType Directory -Force -Path 'resources\voices\native' | Out-Null
& $aria -i 'tools/_dl/native/kaikki_ogg_input.txt' `
    --all-proxy='http://127.0.0.1:7897' `
    --user-agent='YouGerm-VoicePack-Builder/1.0 (offline German pronunciation pack; local build; contact: yougerm.app)' `
    -c -x2 -s2 --max-concurrent-downloads=2 --max-download-limit=200K `
    --file-allocation=none --max-tries=5 --retry-wait=30 --lowest-speed-limit=1K `
    --auto-save-interval=15 `
    --dir='resources/voices/native' `
    --log='tools/_dl/native/ogg_dl.log' --log-level=notice
Write-Output ('EXIT=' + $LASTEXITCODE)
