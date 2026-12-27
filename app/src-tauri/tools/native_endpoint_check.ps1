# 走代理看真实 HTTP 响应(状态码+body 片段),定位 404 根因
$ErrorActionPreference = 'Continue'
$proxy = 'http://127.0.0.1:7897'
$ua = 'YouGerm-VoicePack-Builder/1.0 (one-shot offline voice pack)'

function Probe($label, $url) {
    Write-Output ('===== ' + $label + ' =====')
    Write-Output ('URL: ' + $url)
    try {
        $r = Invoke-WebRequest -Uri $url -Proxy $proxy -UserAgent $ua -TimeoutSec 30 -MaximumRedirection 5 -ErrorAction Stop
        Write-Output ('STATUS: ' + [int]$r.StatusCode + ' ' + $r.StatusCode)
        $len = if ($r.Content) { $r.Content.Length } else { 0 }
        Write-Output ('CONTENT-LEN: ' + $len)
        if ($r.Content) { Write-Output ('BODY[:600]: ' + ($r.Content.Substring(0, [Math]::Min(600, $r.Content.Length)))) }
    } catch {
        Write-Output ('ERROR: ' + $_.Exception.Message)
        if ($_.Exception.Response) {
            $code = [int]$_.Exception.Response.StatusCode
            Write-Output ('HTTP-STATUS: ' + $code)
            try {
                $sr = New-Object System.IO.StreamReader($_.Exception.Response.GetResponseStream())
                $body = $sr.ReadToEnd()
                Write-Output ('ERRBODY[:600]: ' + $body.Substring(0, [Math]::Min(600, $body.Length)))
            } catch {}
        }
    }
    Write-Output ''
}

Probe 'ExportAudio(Hallo)' 'https://de.wiktionary.org/w/index.php?title=Special:ExportAudio&format=json&sprache=de&wort=Hallo'
Probe 'api.php paraminfo(exportaudio)' 'https://de.wiktionary.org/w/api.php?action=query&meta=siteinfo&format=json&prop=general'
