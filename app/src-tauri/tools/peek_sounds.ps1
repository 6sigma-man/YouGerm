# 抽一条德语含音频条目,定位 sounds/audio/ogg_url 字段结构
$ErrorActionPreference = 'Stop'
$dst = 'e:\funny_project\YouGerm\app\src-tauri\tools\_dl\kaikki\de-extract.jsonl'
$line = Get-Content $dst -TotalCount 1
$i = $line.IndexOf('"sounds"')
if ($i -ge 0) {
    Write-Output '--- Hallo sounds[] slice ---'
    Write-Output $line.Substring($i, [Math]::Min(700, $line.Length - $i))
} else {
    Write-Output 'no sounds in line1; searching first line with ogg_url...'
    $hit = Select-String -Path $dst -Pattern 'ogg_url' -SimpleMatch | Select-Object -First 1
    $l = $hit.Line
    $j = $l.IndexOf('"sounds"')
    Write-Output $l.Substring($j, [Math]::Min(700, $l.Length - $j))
}
