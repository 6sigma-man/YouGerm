# 统计 de-extract 各语言条目量级(证明含英/中/汉字等,并给出 de 占比)
$ErrorActionPreference = 'Stop'
$dst = 'e:\funny_project\YouGerm\app\src-tauri\tools\_dl\kaikki\de-extract.jsonl'
$codes = @('de','en','zh','fr','la','ja','ru','es')
$cnt = @{}
foreach ($c in $codes) { $cnt[$c] = 0 }
$total = 0; $cjk = 0
$sr = New-Object System.IO.StreamReader($dst, [System.Text.Encoding]::UTF8)
while ($null -ne ($line = $sr.ReadLine())) {
    $total++
    $idx = $line.IndexOf('"lang_code": "')
    if ($idx -ge 0) {
        $s = $idx + '"lang_code": "'.Length
        $e = $line.IndexOf('"', $s)
        if ($e -gt $s) {
            $code = $line.Substring($s, $e - $s)
            if ($cnt.ContainsKey($code)) { $cnt[$code]++ }
        }
    }
    # headword 首个字符是否 CJK(汉字)
    $wi = $line.IndexOf('"word": "')
    if ($wi -ge 0) {
        $ws = $wi + '"word": "'.Length
        if ($ws -lt $line.Length) {
            $ch = $line[$ws]
            $u = [int][char]$ch
            if ($u -ge 0x4E00 -and $u -le 0x9FFF) { $cjk++ }
        }
    }
}
$sr.Close()
Write-Output ('total lines=' + $total)
foreach ($c in $codes) { Write-Output ('lang_code=' + $c.PadRight(3) + ' -> ' + $cnt[$c]) }
Write-Output ('word 首字符为汉字(CJK)的行数=' + $cjk)
