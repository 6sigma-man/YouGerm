# 构建/测试 gen_voice_pack example(带 RustTool 环境)
$env:RUSTUP_HOME = 'E:\RustTool\rustup'
$env:CARGO_HOME = 'E:\RustTool\cargo'
$env:PATH = 'E:\RustTool\cargo\bin;' + $env:PATH
Set-Location 'e:\funny_project\YouGerm\app\src-tauri'
Write-Output '=== cargo test --release --example gen_voice_pack ==='
cargo test --release --example gen_voice_pack 2>&1 | Select-Object -Last 25
Write-Output ('EXIT=' + $LASTEXITCODE)
