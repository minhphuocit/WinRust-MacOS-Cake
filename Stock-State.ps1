$ErrorActionPreference='Stop'
$stockState=Join-Path $env:LOCALAPPDATA 'CakeTools\stock-backup.xml'
$legacyState=Join-Path $env:USERPROFILE 'CakeTools-WSearch-Backup.xml'
$searchKey='HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\SearchApp.exe'
$taskKey='HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe'
$runKey='HKCU:\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer'
$serviceKey='HKLM:\SYSTEM\CurrentControlSet\Services\WSearch'
$searchValue="$env:windir\System32\cmd.exe /d /c exit"
$taskDir=Join-Path $env:ProgramFiles 'CakeTools'
$taskExe=Join-Path $taskDir 'rtaskmgr-win32.exe'
$taskValue='"'+$taskExe+'"'
function Assert-Admin {
    $p=New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (!$p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run in PowerShell Administrator.' }
}
function Read-Value($path,$name) {
    $k=Get-Item -LiteralPath $path -ErrorAction SilentlyContinue
    if ($k -and ($k.GetValueNames() -contains $name)) {
        return [pscustomobject]@{Exists=$true;Value=$k.GetValue($name,$null,[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames);Kind=$k.GetValueKind($name).ToString()}
    }
    [pscustomobject]@{Exists=$false;Value=$null;Kind=$null}
}
function Write-Value($path,$name,$value,$kind) {
    if (!(Test-Path -LiteralPath $path)) { New-Item -Path $path -Force | Out-Null }
    New-ItemProperty -LiteralPath $path -Name $name -Value $value -PropertyType $kind -Force | Out-Null
}
function Restore-Value($path,$name,$old,$expected) {
    $cur=Read-Value $path $name
    if (!$cur.Exists -or [string]$cur.Value -ne [string]$expected) { return }
    if ($old.Exists) { Write-Value $path $name $old.Value $old.Kind }
    else { Remove-ItemProperty -LiteralPath $path -Name $name }
}
function Read-ServiceState {
    $s=Get-ItemProperty -LiteralPath $serviceKey
    [pscustomobject]@{Start=[int]$s.Start;DelayedAutoStart=$s.DelayedAutoStart;WasRunning=((Get-Service WSearch).Status -eq 'Running')}
}
function Restore-Service($s) {
    $mode=switch ([int]$s.Start) {2 {if($s.DelayedAutoStart -eq 1){'delayed-auto'}else{'auto'}} 3 {'demand'} 4 {'disabled'} default {throw 'Unsupported saved WSearch start mode.'}}
    & sc.exe config WSearch start= $mode
    if($LASTEXITCODE -ne 0){throw 'Cannot restore WSearch startup mode.'}
    if($s.WasRunning){Start-Service WSearch}
    else {Stop-Service WSearch -ErrorAction Stop}
}
