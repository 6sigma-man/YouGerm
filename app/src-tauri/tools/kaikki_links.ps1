# 抓 kaikki 德语版 rawdata 页,列出 de-extract 真实下载链接(不臆造 URL)
$ErrorActionPreference = 'Continue'
$proxy = 'http://127.0.0.1:7897'
foreach ($page in 'https://kaikki.org/dewiktionary/rawdata.html','https://kaikki.org/dictionary/rawdata.html') {
    Write-Output ('===== ' + $page + ' =====')
    try {
        $r = Invoke-WebRequest -Uri $page -Proxy $proxy -UserAgent 'Mozilla/5.0 YouGerm-Builder' -TimeoutSec 40 -UseBasicParsing -ErrorAction Stop
        $m = [regex]::Matches($r.Content, 'href="([^"]*(?:extract|audio)[^"]*)"')
        foreach ($x in $m) { Write-Output $x.Groups[1].Value }
    } catch {
        Write-Output ('ERROR: ' + $_.Exception.Message)
    }
    Write-Output ''
}
