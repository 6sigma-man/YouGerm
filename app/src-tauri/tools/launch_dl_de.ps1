# 分离后台启动 de-extract 下载进程
$dir = 'e:\funny_project\YouGerm\app\src-tauri\tools\_dl\kaikki'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$script = 'e:\funny_project\YouGerm\app\src-tauri\tools\dl_de_extract.ps1'
$p = Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',$script `
    -WorkingDirectory 'e:\funny_project\YouGerm\app\src-tauri\tools' -WindowStyle Hidden -PassThru `
    -RedirectStandardOutput (Join-Path $dir 'dl.out.log') -RedirectStandardError (Join-Path $dir 'dl.err.log')
Write-Output ('PID=' + $p.Id)
