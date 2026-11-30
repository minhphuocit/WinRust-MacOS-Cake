[CmdletBinding()]
param([ValidateSet('Start','Stop','Status','Enable','Disable')][string]$Mode='Status')
$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'cake-hotkeys.exe'
$link=Join-Path ([Environment]::GetFolderPath('Startup')) 'CakeTools-Hotkeys.lnk'
function OwnedHelper {
    Get-Process -Name 'cake-hotkeys' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }
}
function StartHelper {
    foreach ($n in @('cake-hotkeys.exe','rust-search.exe','rtaskmgr-win32.exe')) {
        if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $n))) { throw "Missing $n" }
    }
    if (!(OwnedHelper)) {
        $p=Start-Process -FilePath $exe -WorkingDirectory $PSScriptRoot -PassThru
        Start-Sleep -Milliseconds 800
        if ($p.HasExited) { throw 'Hotkey helper exited. Check cake-hotkeys.log.' }
    }
    Write-Host 'Hotkey helper started. Test standalone Win, Win+S, Win+R, Ctrl+Shift+Esc and Win+Shift+S.'
}
switch ($Mode) {
    'Start' { StartHelper }
    'Stop' { OwnedHelper | Stop-Process; Write-Host 'Hotkey helper stopped; use Restore-Stock.ps1 to remove any stock restrictions.' }
    'Enable' {
        StartHelper
        $ws=New-Object -ComObject WScript.Shell
        $s=$ws.CreateShortcut($link); $s.TargetPath=$exe; $s.WorkingDirectory=$PSScriptRoot; $s.Description='CakeTools keyboard shortcuts'; $s.Save()
        Write-Host "Startup shortcut created: $link"
    }
    'Disable' {
        if (Test-Path -LiteralPath $link) { Remove-Item -LiteralPath $link -Force }
        OwnedHelper | Stop-Process
        Write-Host 'Startup disabled; use Restore-Stock.ps1 to remove any stock restrictions.'
    }
    'Status' {
        Get-Process explorer,cake-hotkeys,rust-search,rtaskmgr-win32 -ErrorAction SilentlyContinue | Select-Object ProcessName,Id,@{n='WS_MiB';e={[math]::Round($_.WorkingSet64/1MB,2)}},@{n='Private_MiB';e={[math]::Round($_.PrivateMemorySize64/1MB,2)}},Path | Format-Table -AutoSize
        Write-Host "Startup enabled: $(Test-Path -LiteralPath $link)"
        $log=Join-Path $PSScriptRoot 'cake-hotkeys.log'
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 8 }
    }
}
