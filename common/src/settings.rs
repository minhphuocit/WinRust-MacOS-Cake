//! Native fallback, explicit user action only. Never stop or restart Explorer.
use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

/// Limit fallback to simple Windows Settings page identifiers, not arbitrary commands or URI arguments.
fn valid(uri: &str) -> bool {
    uri.len() <= 128 && uri.strip_prefix("ms-settings:")
        .is_some_and(|p| p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

/// Success means Windows accepted the launch, not that the page has rendered.
pub fn open_original(uri: &str) -> io::Result<()> {
    if !valid(uri) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid Settings URI")); }
    let file: Vec<u16> = uri.encode_utf16().chain([0]).collect();
    let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    let code = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), null(), null(), SW_SHOWNORMAL) } as isize;
    if code > 32 { Ok(()) } else { Err(io::Error::other(format!("Windows rejected Settings activation (ShellExecuteW: {code})"))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_uri_only() {
        for uri in ["ms-settings:", "ms-settings:display", "ms-settings:network-wifi"] { assert!(valid(uri)); }
        for uri in ["cmd.exe", "https://example.com", "ms-settings:display; calc", "ms-settings:display\0", "ms-settings:display?x=y"] { assert!(!valid(uri)); }
    }
}
