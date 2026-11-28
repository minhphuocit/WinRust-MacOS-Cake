[CmdletBinding()]
param()
. "$PSScriptRoot\Stock-State.ps1"
Assert-Admin
if(Test-Path -LiteralPath $stockState){
    $s=Import-Clixml -LiteralPath $stockState
}else{
    if(!(Test-Path -LiteralPath $legacyState)){throw 'No saved stock configuration. No changes made.'}
    $none=[pscustomobject]@{Exists=$false;Value=$null;Kind=$null}
    $s=[pscustomobject]@{Service=(Import-Clixml -LiteralPath $legacyState);Search=$none;Task=$none;Run=$none}
    Write-Warning 'Restoring legacy manual configuration; previous NoRun value was not saved.'
}
Restore-Value $taskKey 'Debugger' $s.Task $taskValue
Restore-Value $runKey 'NoRun' $s.Run 1
Restore-Value $searchKey 'Debugger' $s.Search $searchValue
Restore-Service $s.Service
& "$PSScriptRoot\Run-CakeTools.ps1" -Mode Disable
# Keep backup and binaries for manual verification, do not delete unrelated files.
Write-Host 'Stock settings restored. Sign out/in if Run policy still applies. Backup retained.'
