# 分离后台启动 ogg 批量下载
$dir = 'e:\funny_project\YouGerm\app\src-tauri\tools\_dl\native'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$script = 'e:\funny_project\YouGerm\app\src-tauri\tools\dl_native_ogg.ps1'
$p = Start-Process powershell -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',$script `
    -WorkingDirectory 'e:\funny_project\YouGerm\app\src-tauri\tools' -WindowStyle Hidden -PassThru `
    -RedirectStandardOutput (Join-Path $dir 'ogg_dl.out.log') -RedirectStandardError (Join-Path $dir 'ogg_dl.err.log')
Write-Output ('PID=' + $p.Id)
