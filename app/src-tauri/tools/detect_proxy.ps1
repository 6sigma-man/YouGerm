# 本地读取系统代理配置(零外部调用)
$ErrorActionPreference = 'Continue'
Write-Output '=== WinHTTP ==='
netsh winhttp show proxy
Write-Output '=== WinINET 注册表 ==='
$k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$p = Get-ItemProperty -Path $k
Write-Output ("ProxyEnable=" + $p.ProxyEnable)
Write-Output ("ProxyServer=" + $p.ProxyServer)
Write-Output ("AutoConfigURL=" + $p.AutoConfigURL)
Write-Output '=== 环境变量代理 ==='
Get-ChildItem env: | Where-Object { $_.Name -match 'proxy' } | ForEach-Object { Write-Output ($_.Name + '=' + $_.Value) }
Write-Output '=== 常见本地代理端口监听探测(仅本机 Get-NetTCPConnection) ==='
foreach ($port in 7890,7897,10808,10809,1080,7891,33210,8118,8888,12334,20170,53736,53734) {
    $l = Get-NetTCPConnection -State Listen -LocalPort $port -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($l) { Write-Output ("LISTEN 127.0.0.1:" + $port) }
}
