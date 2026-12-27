# 用 MediaWiki 官方 API 正确姿势取发音文件(单次真实调用验证结构)
$ErrorActionPreference = 'Continue'
$proxy = 'http://127.0.0.1:7897'
$ua = 'YouGerm-VoicePack-Builder/1.0 (one-shot offline voice pack)'

function GetJson($label, $url) {
    Write-Output ('===== ' + $label + ' =====')
    Write-Output ('URL: ' + $url)
    try {
        $r = Invoke-WebRequest -Uri $url -Proxy $proxy -UserAgent $ua -TimeoutSec 30 -UseBasicParsing -ErrorAction Stop
        Write-Output ('STATUS: ' + [int]$r.StatusCode)
        Write-Output ('BODY: ' + $r.Content.Substring(0, [Math]::Min(1600, $r.Content.Length)))
    } catch {
        Write-Output ('ERROR: ' + $_.Exception.Message)
    }
    Write-Output ''
}

# 1) 词条用到的文件列表(挑出 .ogg/.mp3 音频)
GetJson 'images(Hallo)' 'https://de.wiktionary.org/w/api.php?action=query&titles=Hallo&prop=images&format=json&imlimit=500&redirects=1'
# 2) 直接取一个已知音频文件的下载地址结构(常见命名 De-Hallo)
GetJson 'imageinfo(De-Hallo.oga)' 'https://de.wiktionary.org/w/api.php?action=query&titles=File:De-Hallo.oga&prop=imageinfo&iiprop=url&format=json&redirects=1'
