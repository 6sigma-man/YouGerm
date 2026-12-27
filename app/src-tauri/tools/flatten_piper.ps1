$ErrorActionPreference = 'Stop'
$dst = 'e:\funny_project\YouGerm\app\src-tauri\tools\piper'
$src = Join-Path $dst 'piper'

Write-Output '=== 迁移前 tools/piper 顶层 ==='
Get-ChildItem $dst | Select-Object Name

# 把嵌套 piper/ 里的所有内容上移到 tools/piper/
Get-ChildItem $src -Force | ForEach-Object {
    $target = Join-Path $dst $_.Name
    if (Test-Path $target) {
        Write-Output ("跳过(目标已存在): " + $_.Name)
    } else {
        Move-Item -LiteralPath $_.FullName -Destination $dst -Force
        Write-Output ("已上移: " + $_.Name)
    }
}

# 若嵌套目录已空则删除
if ((Test-Path $src) -and -not (Get-ChildItem $src -Force)) {
    Remove-Item $src -Force
    Write-Output '已删除空的嵌套 piper/ 目录'
}

Write-Output '=== 迁移后 tools/piper 顶层(应含 exe+onnx+espeak-ng-data) ==='
Get-ChildItem $dst | Select-Object Name,Length
Write-Output '=== locate_piper 三条件自检 ==='
"piper.exe 存在 : " + (Test-Path (Join-Path $dst 'piper.exe'))
"espeak-ng-data : " + (Test-Path (Join-Path $dst 'espeak-ng-data'))
"*.onnx 模型     : " + [bool](Get-ChildItem $dst -Filter *.onnx -ErrorAction SilentlyContinue)
