[CmdletBinding()]
param([ValidateSet('Start','Stop','Status','Enable','Disable')][string]$Mode='Status')
$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'cake-hotkeys.exe'
$link=Join-Path ([Environment]::GetFolderPath('Startup')) 'CakeTools-Hotkeys.lnk'
function OwnedHelper {
    Get-Process -Name 'cake-hotkeys' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }
}
function StopOwned {
    OwnedHelper | Stop-Process
    $ui=Join-Path $PSScriptRoot 'rust-search.exe'
    Get-Process -Name 'rust-search' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $ui } | Stop-Process
}
function StartHelper {
    $taskKey='HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe'
    $taskDebugger=(Get-ItemProperty -LiteralPath $taskKey -Name Debugger -ErrorAction SilentlyContinue).Debugger
    if ($taskDebugger -eq ('"'+(Join-Path $env:ProgramFiles 'CakeTools\rtaskmgr-win32.exe')+'"')) {
        Write-Warning 'Legacy Task Manager redirect is still active. Run Restore-Stock.ps1 as administrator before upgrading.'
    }
    foreach ($n in @('cake-hotkeys.exe','rust-search.exe')) {
        if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $n))) { throw "Missing $n" }
    }
    if (!(OwnedHelper)) {
        if (Get-Process -Name 'cake-hotkeys' -ErrorAction SilentlyContinue) { throw 'Another CakeTools helper is active. Stop the old version before starting this one.' }
        $p=Start-Process -FilePath $exe -WorkingDirectory $PSScriptRoot -PassThru
        Start-Sleep -Milliseconds 800
        if ($p.HasExited) { throw 'Hotkey helper exited. Check cake-hotkeys.log.' }
    }
    Write-Host 'Hotkey helper started. Win+S / Win+R; standalone Win suppressed. Ctrl+Shift+Esc and Win+Shift+S remain available.'
}
switch ($Mode) {
    'Start' { StartHelper }
    'Stop' { StopOwned; Write-Host 'Hotkey helper stopped; use Restore-Stock.ps1 to remove any stock restrictions.' }
    'Enable' {
        StartHelper
        $ws=New-Object -ComObject WScript.Shell
        $s=$ws.CreateShortcut($link); $s.TargetPath=$exe; $s.WorkingDirectory=$PSScriptRoot; $s.Description='CakeTools keyboard shortcuts'; $s.Save()
        Write-Host "Startup shortcut created: $link"
    }
    'Disable' {
        if (Test-Path -LiteralPath $link) {
            $ws=New-Object -ComObject WScript.Shell
            if ($ws.CreateShortcut($link).TargetPath -eq $exe) {Remove-Item -LiteralPath $link -Force}
            else {Write-Warning 'Startup shortcut points to a different CakeTools directory; not removed.'}
        }
        StopOwned
        Write-Host 'Startup disabled; use Restore-Stock.ps1 to remove any stock restrictions.'
    }
    'Status' {
        Get-Process cake-hotkeys,rust-search -ErrorAction SilentlyContinue | Select-Object ProcessName,Id,@{n='WS_MiB';e={[math]::Round($_.WorkingSet64/1MB,2)}},@{n='Private_MiB';e={[math]::Round($_.PrivateMemorySize64/1MB,2)}},Path | Format-Table -AutoSize
        Write-Host "Startup enabled: $(Test-Path -LiteralPath $link)"
        $log=Join-Path $PSScriptRoot 'cake-hotkeys.log'
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 8 }
    }
}
