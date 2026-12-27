# Check whether the largest frame of flag icon.ico is really embedded in exes (byte-level, bypasses shell icon cache)
$ico = [System.IO.File]::ReadAllBytes("E:\funny_project\YouGerm\app\src-tauri\icons\icon.ico")
$count = [System.BitConverter]::ToUInt16($ico, 4)
"icon.ico frames: $count"
$bestOff = 0; $bestSize = 0
for ($k = 0; $k -lt $count; $k++) {
  $off = 6 + $k * 16
  $w = $ico[$off]; $h = $ico[$off + 1]
  $size = [System.BitConverter]::ToUInt32($ico, $off + 8)
  $dataOff = [System.BitConverter]::ToUInt32($ico, $off + 12)
  $isPng = $ico[$dataOff] -eq 0x89 -and $ico[$dataOff + 1] -eq 0x50
  "  {0}x{1}  {2}B  {3}" -f $(if ($w) { $w } else { 256 }), $(if ($h) { $h } else { 256 }), $size, $(if ($isPng) { "PNG" } else { "BMP" })
  if ($size -gt $bestSize) { $bestOff = $dataOff; $bestSize = $size }
}
$probe = $ico[($bestOff + 80)..($bestOff + 207)]
$lat = [System.Text.Encoding]::GetEncoding(28591)
$probeS = $lat.GetString($probe)
foreach ($target in @(
  "E:\funny_project\YouGerm\app\src-tauri\target\release\app.exe",
  "E:\funny_project\YouGerm\app\src-tauri\target\release\bundle\nsis\YouGerm_1.0.1_x64-setup.exe"
)) {
  $bytes = [System.IO.File]::ReadAllBytes($target)
  $hayS = $lat.GetString($bytes)
  $idx = $hayS.IndexOf($probeS)
  "{0}: flag-ico largest frame {1} (size {2} KB)" -f (Split-Path $target -Leaf), $(if ($idx -ge 0) { "EMBEDDED at $idx" } else { "NOT FOUND -> icon not in binary" }), [int]($bytes.Length / 1KB)
}
