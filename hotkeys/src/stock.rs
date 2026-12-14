//! WSearch only. The hotkey helper never elevates itself or its UI children.
//! A short-lived, explicitly elevated Windows PowerShell command changes the
//! service and records the original settings in a machine-wide registry value.
use std::{ffi::OsString, os::windows::ffi::{OsStringExt, OsStrExt}, path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_SERVICE_DOES_NOT_EXIST, WAIT_OBJECT_0},
    System::{Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD}, Services::*,
        SystemInformation::GetSystemDirectoryW, Threading::{GetExitCodeProcess, WaitForSingleObject}},
    UI::{Shell::{ShellExecuteExW, SHELLEXECUTEINFOW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NOASYNC}, WindowsAndMessaging::SW_HIDE},
};

const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$mutex = [System.Threading.Mutex]::new($false, 'Global\CakeTools-WSearch-v105')
$locked = $false
try {
    try { $locked = $mutex.WaitOne(15000) }
    catch [System.Threading.AbandonedMutexException] { $locked = $true }
    if (-not $locked) { throw 'WSearch operation busy.' }
    $service = Get-Service -Name WSearch -ErrorAction Stop
    $path = 'HKLM:\SYSTEM\CurrentControlSet\Services\WSearch'
    $state = 'HKLM:\SOFTWARE\CakeTools\StockSearch-v105'
    $reg = Get-ItemProperty -LiteralPath $path
    if ([int]$reg.Start -eq 4 -and $service.Status -eq 'Stopped') { exit 0 }
    if ([int]$reg.Start -notin @(2,3,4)) { throw 'Unsupported WSearch startup type.' }
    if ($service.Status -notin @('Running','Stopped')) { throw 'WSearch is transitioning; retry later.' }
    if ($service.DependentServices | Where-Object Status -ne 'Stopped') { throw 'WSearch has active dependent services.' }
    # One atomic DWORD stores the original startup mode (bits 0-2),
    # delayed-start flag (bit 3), and running flag (bit 4). Never overwrite it.
    if (-not (Test-Path -LiteralPath $state)) { New-Item -Path $state -Force | Out-Null }
    $old = Get-ItemProperty -LiteralPath $state -Name Original -ErrorAction SilentlyContinue
    if ($null -eq $old) {
        $saved = [int]$reg.Start
        if ($reg.DelayedAutoStart -eq 1) { $saved = $saved -bor 8 }
        if ($service.Status -eq 'Running') { $saved = $saved -bor 16 }
        New-ItemProperty -LiteralPath $state -Name Original -PropertyType DWord -Value $saved -ErrorAction Stop | Out-Null
    } else {
        $saved = [int]$old.Original
        if ($saved -lt 0 -or $saved -gt 31 -or ($saved -band 7) -notin @(2,3,4)) { throw 'Invalid restoration state.' }
    }
    Set-Service -Name WSearch -StartupType Disabled -ErrorAction Stop
    $service.Refresh()
    if ($service.Status -ne 'Stopped') {
        # sc stop does not recursively stop dependent services.
        & (Join-Path ([Environment]::SystemDirectory) 'sc.exe') stop WSearch | Out-Null
        $rc = $LASTEXITCODE
        $service.Refresh()
        if ($rc -ne 0 -and $service.Status -notin @('Stopped','StopPending')) { throw "WSearch stop failed ($rc)." }
        $service.WaitForStatus([System.ServiceProcess.ServiceControllerStatus]::Stopped,[TimeSpan]::FromSeconds(15))
    }
    if ((Get-ItemProperty -LiteralPath $path -Name Start).Start -ne 4) { throw 'WSearch startup verification failed.' }
    $service.Refresh()
    if ($service.Status -ne 'Stopped') { throw 'WSearch is still running.' }
    exit 0
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
} finally {
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
"#;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
fn wide_path(p: &std::path::Path) -> Vec<u16> { p.as_os_str().encode_wide().chain(Some(0)).collect() }
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8;64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::with_capacity(bytes.len().div_ceil(3)*4);
    for c in bytes.chunks(3) {
        let a = c[0] as usize;
        let b = c.get(1).copied().unwrap_or(0) as usize;
        let d = c.get(2).copied().unwrap_or(0) as usize;
        result.push(ALPHABET[a >> 2] as char);
        result.push(ALPHABET[((a & 3)<<4)|(b>>4)] as char);
        result.push(if c.len()>1 { ALPHABET[((b&15)<<2)|(d>>6)] as char } else {'='});
        result.push(if c.len()>2 { ALPHABET[d&63] as char } else {'='});
    }
    result
}

// True also means WSearch is not installed. Never ask for UAC in either case.
fn already_off() -> Result<bool, String> {
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() { return Err(format!("OpenSCManagerW: {}", GetLastError())); }
        let service = OpenServiceW(scm, wide("WSearch").as_ptr(), SERVICE_QUERY_STATUS);
        let code = GetLastError();
        CloseServiceHandle(scm);
        if service.is_null() {
            return if code == ERROR_SERVICE_DOES_NOT_EXIST { Ok(true) } else { Err(format!("OpenServiceW: {code}")) };
        }
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        let ok = QueryServiceStatus(service, &mut status);
        let code = GetLastError();
        CloseServiceHandle(service);
        if ok == 0 { return Err(format!("QueryServiceStatus: {code}")); }
        if status.dwCurrentState != SERVICE_STOPPED { return Ok(false); }
        let mut start = 0u32;
        let mut len = 4u32;
        let code = RegGetValueW(HKEY_LOCAL_MACHINE, wide(r"SYSTEM\CurrentControlSet\Services\WSearch").as_ptr(),
            wide("Start").as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&mut start as *mut u32).cast(), &mut len);
        if code != 0 || len != 4 { return Err(format!("WSearch Start read failed: {code}")); }
        Ok(start == SERVICE_DISABLED)
    }
}

pub fn disable_search() -> Result<(), String> {
    if already_off()? { return Ok(()); }
    let mut buffer = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if n == 0 || n >= buffer.len() { return Err("Cannot locate System32".into()); }
    let system = PathBuf::from(OsString::from_wide(&buffer[..n]));
    let executable = wide_path(&system.join(r"WindowsPowerShell\v1.0\powershell.exe"));
    let directory = wide_path(&system);
    let verb = wide("runas");
    let bytes: Vec<u8> = SCRIPT.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let args = wide(&format!("-NoProfile -NonInteractive -EncodedCommand {}", base64(&bytes)));
    // The command is embedded; no writable external script is elevated.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = executable.as_ptr();
    info.lpParameters = args.as_ptr();
    info.lpDirectory = directory.as_ptr();
    info.nShow = SW_HIDE;
    unsafe {
        if ShellExecuteExW(&mut info) == 0 { return Err(format!("WSearch elevation declined or failed: {}", GetLastError())); }
        if info.hProcess.is_null() { return Err("No WSearch operation process handle".into()); }
        // Runs before installing the keyboard hook; no blocked hook callbacks.
        let wait = WaitForSingleObject(info.hProcess, 45_000);
        let mut exit = 1;
        let ok = wait == WAIT_OBJECT_0 && GetExitCodeProcess(info.hProcess, &mut exit) != 0;
        CloseHandle(info.hProcess);
        if !ok { return Err("WSearch operation not confirmed; it may still be finishing".into()); }
        if exit != 0 { return Err(format!("WSearch operation failed (exit {exit}); use Restore-Stock.ps1 if necessary")); }
    }
    if already_off()? { Ok(()) } else { Err("WSearch is not disabled and stopped".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn base64_vectors() {
        for (input, expected) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(input.as_bytes()), expected);
        }
    }
    #[test] fn command_size_is_bounded() {
        let bytes: Vec<u8> = SCRIPT.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(base64(&bytes).len()+128 < 30_000);
    }
}
