# 验证 generator=images 一次拿 ogg 直链结构
$ErrorActionPreference = 'Continue'
$u = 'https://de.wiktionary.org/w/api.php?action=query&generator=images&titles=Hallo&prop=imageinfo&iiprop=url&format=json&redirects=1&iilimit=100'
$r = Invoke-WebRequest -Uri $u -Proxy 'http://127.0.0.1:7897' -UserAgent 'YouGerm-VoicePack-Builder/1.0' -TimeoutSec 30 -UseBasicParsing
Write-Output ('STATUS=' + [int]$r.StatusCode)
Write-Output $r.Content
