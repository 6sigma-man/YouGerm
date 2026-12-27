$dl = 'E:\funny_project\YouGerm\app\src-tauri\tools\_dl'
$ghPiper = 'https://gh-proxy.com/https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip'
$hfOnnxHi  = 'https://hf-mirror.com/rhasspy/piper-voices/resolve/v1.0.0/de/de_DE/Thorsten/high/de_DE-Thorsten-high.onnx'
$hfOnnxMain= 'https://hf-mirror.com/rhasspy/piper-voices/resolve/main/de/de_DE/Thorsten/high/de_DE-Thorsten-high.onnx'
$hfJsonHi  = 'https://hf-mirror.com/rhasspy/piper-voices/resolve/v1.0.0/de/de_DE/Thorsten/high/de_DE-Thorsten-high.onnx.json'
$hfJsonMain= 'https://hf-mirror.com/rhasspy/piper-voices/resolve/main/de/de_DE/Thorsten/high/de_DE-Thorsten-high.onnx.json'

$lines = @(
  $ghPiper,  "  out=piper_windows_amd64.zip",  "  dir=$dl",
  # 同一文件给两个 revision URI：aria2 失败自动降级到 main（一次会话解决 revision 不确定性）
  $hfOnnxHi, "  out=de_DE-Thorsten-high.onnx", "  dir=$dl", "  $hfOnnxMain",
  $hfJsonHi, "  out=de_DE-Thorsten-high.onnx.json", "  dir=$dl", "  $hfJsonMain"
)
Set-Content -Path "$dl\aria2_import.txt" -Value ($lines -join "`n") -Encoding ascii
Write-Output "=== aria2_import.txt ==="; Get-Content "$dl\aria2_import.txt" | Out-String | Write-Output
