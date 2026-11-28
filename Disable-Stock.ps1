[CmdletBinding()]
param()
. "$PSScriptRoot\Stock-State.ps1"
Assert-Admin
foreach($n in @('cake-hotkeys.exe','rust-search.exe','rtaskmgr-win32.exe','Run-CakeTools.ps1')) {
    if(!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $n))){throw "Missing $n; run from CakeTools-Bin."}
}
$search=Read-Value $searchKey 'Debugger'; $task=Read-Value $taskKey 'Debugger'; $run=Read-Value $runKey 'NoRun'
if($search.Exists -and $search.Value -ne $searchValue){throw 'Foreign SearchApp debugger; not modified.'}
if($task.Exists -and $task.Value -ne $taskValue){throw 'Foreign Task Manager debugger; not modified.'}
if($run.Exists -and $run.Value -notin @(0,1)){throw 'Unexpected existing NoRun policy.'}
# A previous manual configuration can be adopted using the service backup.
if(!(Test-Path -LiteralPath $stockState)) {
    $svc=Read-ServiceState
    $legacy=Test-Path -LiteralPath $legacyState
    if($legacy){$svc=Import-Clixml -LiteralPath $legacyState}
    $none=[pscustomobject]@{Exists=$false;Value=$null;Kind=$null}
    if($legacy -and $search.Exists -and $search.Value -eq $searchValue){$search=$none}
    if($legacy -and $task.Exists -and $task.Value -eq $taskValue){$task=$none}
    if($legacy -and $run.Exists -and $run.Value -eq 1){$run=$none;Write-Warning 'Adopting previous NoRun=1. Its earlier value was not recorded.'}
    New-Item -ItemType Directory -Path (Split-Path -Parent $stockState) -Force | Out-Null
    [pscustomobject]@{Service=$svc;Search=$search;Task=$task;Run=$run} | Export-Clixml -LiteralPath $stockState
}
# Do not overwrite an unrelated executable in Program Files.
if(Test-Path -LiteralPath $taskExe){
    if((Get-FileHash -LiteralPath $taskExe).Hash -ne (Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'rtaskmgr-win32.exe')).Hash){throw "Existing $taskExe differs; restore old redirect first."}
}else{
    New-Item -ItemType Directory -Path $taskDir -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'rtaskmgr-win32.exe') -Destination $taskExe
}
Write-Warning 'This is an optional Windows 10 workaround, not a supported Search replacement policy. Start Search and stock Run/New Task can be affected. Keep PowerShell open to restore.'
# Enable keyboard replacement before restricting stock entry points.
& "$PSScriptRoot\Run-CakeTools.ps1" -Mode Enable
try {
    Stop-Service WSearch -ErrorAction Stop
    Set-Service WSearch -StartupType Disabled
    Write-Value $searchKey 'Debugger' $searchValue 'String'
    Write-Value $runKey 'NoRun' 1 'DWord'
    Write-Value $taskKey 'Debugger' $taskValue 'String'
    Get-Process SearchApp -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Get-Service WSearch | Format-Table Status,Name
    Write-Host 'Stock restrictions applied. Test Win+S, Win+R, Ctrl+Shift+Esc and Win+Shift+S. Sign out/in if needed.'
}catch{
    Write-Warning 'Partial change; restoring saved stock configuration.'
    & "$PSScriptRoot\Restore-Stock.ps1"
    throw
}
