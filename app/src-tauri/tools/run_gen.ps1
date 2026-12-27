# 运行 gen_voice_pack example,参数透传(如 native-emit / native-parse / piper ...)
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Args2)
$env:RUSTUP_HOME = 'E:\RustTool\rustup'
$env:CARGO_HOME = 'E:\RustTool\cargo'
$env:PATH = 'E:\RustTool\cargo\bin;' + $env:PATH
Set-Location 'e:\funny_project\YouGerm\app\src-tauri'
Write-Output ('=== cargo run --release --example gen_voice_pack -- ' + ($Args2 -join ' ') + ' ===')
cargo run --release --example gen_voice_pack -- $Args2 2>&1 | Select-Object -Last 20
Write-Output ('EXIT=' + $LASTEXITCODE)
