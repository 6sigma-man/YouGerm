# 验证 Commons Special:FilePath 按文件名取真实 ogg(单次)
$ErrorActionPreference = 'Continue'
$proxy = 'http://127.0.0.1:7897'
$out = Join-Path $PSScriptRoot '_dl\probe\De-Hallo-test.ogg'
New-Item -ItemType Directory -Force -Path (Split-Path $out) | Out-Null
$u = 'https://commons.wikimedia.org/wiki/Special:FilePath/De-Hallo.ogg'
Write-Output ('URL=' + $u)
try {
    $r = Invoke-WebRequest -Uri $u -Proxy $proxy -UserAgent 'YouGerm-VoicePack-Builder/1.0' -TimeoutSec 40 -UseBasicParsing -MaximumRedirection 6 -ErrorAction Stop
    [System.IO.File]::WriteAllBytes($out, $r.Content)
    Write-Output ('STATUS=' + [int]$r.StatusCode)
    $bytes = $r.Content
    Write-Output ('bytes=' + $bytes.Length)
    $magic = [System.Text.Encoding]::ASCII.GetString($bytes[0..3])
    Write-Output ('magic=' + $magic)
    Write-Output ('FinalURL=' + $r.BaseResponse.ResponseUri)
} catch {
    Write-Output ('ERROR: ' + $_.Exception.Message)
}
