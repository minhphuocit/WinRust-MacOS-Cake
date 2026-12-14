[CmdletBinding()]
param([string]$Output = (Join-Path $env:USERPROFILE 'Downloads\CakeTools-Bin'))
$ErrorActionPreference = 'Stop'
$Output = [IO.Path]::GetFullPath($Output)
if (Test-Path -LiteralPath $Output) { throw "Output already exists: $Output. Choose another -Output path." }
function Checked([string]$Exe,[string[]]$Arguments) {
    Write-Host "`n=== $Exe $($Arguments -join ' ') ===" -ForegroundColor Cyan
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe failed (exit $LASTEXITCODE): $($Arguments -join ' ')" }
}
$mingw = if ($env:WINRUST_MINGW_BIN) { $env:WINRUST_MINGW_BIN } else { 'C:\msys64\mingw64\bin' }
foreach ($n in @('windres.exe','as.exe','dlltool.exe','gcc.exe')) {
    if (!(Test-Path -LiteralPath (Join-Path $mingw $n))) { throw "Missing MSYS2 tool: $n" }
}
$lib = Join-Path (Split-Path -Parent $mingw) 'lib'
$oldPath=$env:PATH; $oldLib=$env:LIBRARY_PATH; $oldRes=$env:WINRUST_WINDRES; $oldTarget=$env:CARGO_TARGET_DIR; $oldLinker=$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER
$work=Join-Path $env:TEMP ('CakeToolsBuild-' + [guid]::NewGuid().ToString('N'))
$repo=$PSScriptRoot; $helper=Join-Path $repo 'hotkeys'
$target='x86_64-pc-windows-gnu'; $success=$false
New-Item -ItemType Directory -Path $work | Out-Null
try {
    $env:PATH="$mingw;$oldPath"; $env:LIBRARY_PATH="$lib;$oldLib"; $env:WINRUST_WINDRES=Join-Path $mingw 'windres.exe'; $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=Join-Path $mingw 'gcc.exe'
    $head=(Get-Content -LiteralPath (Join-Path $repo 'source-commit.txt') -Raw).Trim()
    $env:CARGO_TARGET_DIR=Join-Path $work 'target-apps'
    Push-Location $repo
    try {
        Checked cargo.exe @('test','--locked','--target',$target,'--workspace')
        Checked cargo.exe @('build','--release','--locked','--target',$target,'-p','rust-search')
    } finally { Pop-Location }
    $appRelease=Join-Path $env:CARGO_TARGET_DIR "$target\release"
    $env:CARGO_TARGET_DIR=Join-Path $work 'target-helper'
    Push-Location $helper
    try {
        Checked cargo.exe @('test','--locked','--target',$target)
        Checked cargo.exe @('build','--release','--locked','--target',$target)
    } finally { Pop-Location }
    $helperExe=Join-Path $env:CARGO_TARGET_DIR "$target\release\cake-hotkeys.exe"
    $stage=Join-Path $work 'portable'
    New-Item -ItemType Directory -Path $stage | Out-Null
    foreach ($n in @('rust-search.exe')) { Copy-Item -LiteralPath (Join-Path $appRelease $n) -Destination $stage }
    Copy-Item -LiteralPath $helperExe -Destination $stage
    foreach ($n in @('LICENSE-MIT','LICENSE-APACHE','LICENSE-MACTRAFFIC','CONTRIBUTORS.md','NOTICE.md')) {
        $p=Join-Path $repo $n
        if (Test-Path -LiteralPath $p) { Copy-Item -LiteralPath $p -Destination $stage -Recurse }
    }
    foreach ($n in @('Run-CakeTools.ps1','Restore-Stock.ps1','Stock-State.ps1','README.md','AUDIT-v1.0.3.md','AUDIT-v1.0.4.md','VERSION')) { Copy-Item -LiteralPath (Join-Path $PSScriptRoot $n) -Destination $stage }
    Set-Content -LiteralPath (Join-Path $stage 'source-commit.txt') -Value $head -Encoding ASCII
    Get-ChildItem -LiteralPath $stage -Filter '*.exe' | Get-FileHash -Algorithm SHA256 | Select-Object @{n='File';e={Split-Path $_.Path -Leaf}},Hash | Export-Csv -LiteralPath (Join-Path $stage 'SHA256.csv') -NoTypeInformation
    New-Item -ItemType Directory -Path (Split-Path -Parent $Output) -Force | Out-Null
    Move-Item -LiteralPath $stage -Destination $Output
    $success=$true
    Write-Host "BUILD + UNIT TESTS PASS: $Output" -ForegroundColor Green
} finally {
    $env:PATH=$oldPath; $env:LIBRARY_PATH=$oldLib; $env:WINRUST_WINDRES=$oldRes; $env:CARGO_TARGET_DIR=$oldTarget; $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$oldLinker
    if ($success) { Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction Continue }
    else { Write-Host "Build files kept for diagnostics: $work" }
}
