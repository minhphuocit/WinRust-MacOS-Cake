[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$admin = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $admin.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run Restore-Stock.ps1 from an Administrator PowerShell in the extracted CakeTools folder.'
}
# Stop only the executables from this distribution, not Windows shell processes.
foreach ($name in @('cake-hotkeys','rust-search')) {
    $expected = Join-Path $PSScriptRoot "$name.exe"
    foreach ($p in @(Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $expected })) {
        Stop-Process -InputObject $p -ErrorAction Stop
        if (-not $p.WaitForExit(5000)) { throw "Cannot stop $name; close it before restoring." }
    }
}
$state = 'HKLM:\SOFTWARE\CakeTools\StockSearch-v105'
$path = 'HKLM:\SYSTEM\CurrentControlSet\Services\WSearch'
$sc = Join-Path ([Environment]::SystemDirectory) 'sc.exe'
$mutex = [System.Threading.Mutex]::new($false, 'Global\CakeTools-WSearch-v105')
$locked = $false
function Set-SearchMode([string]$mode) {
    & $sc config WSearch start= $mode | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Cannot set WSearch startup mode: $mode" }
}
function Stop-SearchService($service) {
    $service.Refresh()
    if ($service.Status -eq 'Stopped') { return }
    if ($service.DependentServices | Where-Object Status -ne 'Stopped') { throw 'WSearch has active dependent services; no forced stop.' }
    & $sc stop WSearch | Out-Null
    $rc = $LASTEXITCODE
    $service.Refresh()
    if ($rc -ne 0 -and $service.Status -notin @('Stopped','StopPending')) { throw "WSearch stop failed ($rc)." }
    $service.WaitForStatus([System.ServiceProcess.ServiceControllerStatus]::Stopped,[TimeSpan]::FromSeconds(15))
}
try {
    try { $locked = $mutex.WaitOne(15000) }
    catch [System.Threading.AbandonedMutexException] { $locked = $true }
    if (-not $locked) { throw 'WSearch operation busy. Finish the launch/UAC operation first, then retry.' }
    $record = Get-ItemProperty -LiteralPath $state -Name Original -ErrorAction SilentlyContinue
    if ($null -eq $record) {
        Write-Host 'No v1.0.5 WSearch change recorded. Stock hotkeys restored; service unchanged.'
        Write-Host 'For v1.0.2 legacy Disable-Stock settings, use the original v1.0.2 Restore-Stock.ps1.'
        return
    }
    $saved = [int]$record.Original
    $start = $saved -band 7
    if ($saved -lt 0 -or $saved -gt 31 -or $start -notin @(2,3,4)) { throw 'Invalid saved WSearch state; no service changes made.' }
    $delayed = ($saved -band 8) -ne 0
    $running = ($saved -band 16) -ne 0
    $svc = Get-Service -Name WSearch
    $mode = switch ($start) { 2 { if ($delayed) {'delayed-auto'} else {'auto'} }; 3 {'demand'}; 4 {'disabled'} }
    # An already disabled but running service can exist; restore that unusual state too.
    if ($start -eq 4 -and $running) { Set-SearchMode 'demand' }
    else { Set-SearchMode $mode }
    $svc.Refresh()
    if ($running) {
        if ($svc.Status -ne 'Running') {
            & $sc start WSearch | Out-Null
            $rc = $LASTEXITCODE
            $svc.Refresh()
            if ($rc -ne 0 -and $svc.Status -notin @('Running','StartPending')) { throw "WSearch start failed ($rc)." }
            $svc.WaitForStatus([System.ServiceProcess.ServiceControllerStatus]::Running,[TimeSpan]::FromSeconds(15))
        }
        if ($start -eq 4) { Set-SearchMode 'disabled' }
    } else { Stop-SearchService $svc }
    $reg = Get-ItemProperty -LiteralPath $path
    $svc.Refresh()
    if ([int]$reg.Start -ne $start -or ($start -eq 2 -and (($reg.DelayedAutoStart -eq 1) -ne $delayed)) -or ($running -and $svc.Status -ne 'Running') -or (-not $running -and $svc.Status -ne 'Stopped')) {
        throw 'Restoration verification failed. Saved state retained for retry.'
    }
    Remove-ItemProperty -LiteralPath $state -Name Original -ErrorAction Stop
    Write-Host 'WSearch and stock hotkeys restored.' -ForegroundColor Green
} finally {
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
