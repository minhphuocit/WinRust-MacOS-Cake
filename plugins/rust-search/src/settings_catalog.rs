//! Small, read-only catalog of documented Windows 10 Settings URIs.
//! No dependency on WSearch, COM enumeration, registry writes or background indexing.
//! https://learn.microsoft.com/windows/apps/develop/launch/launch-settings
struct Page { uri: &'static str, title: &'static str, aliases: &'static str }
macro_rules! page {
    ($uri:literal, $title:literal, $aliases:literal) => { Page { uri: concat!("ms-settings:", $uri), title: $title, aliases: $aliases } };
}
static PAGES: &[Page] = &[
    page!("", "Settings", "windows settings|system settings|cai dat|cài đặt"),
    page!("display-advancedgraphics", "Graphics settings", "graphic settings|graphics|graphic|gpu settings|gpu preference|graphics performance preference|hardware accelerated gpu scheduling|hags|đồ họa|do hoa"),
    page!("display", "Display settings", "display|screen resolution|monitor|scale|brightness|màn hình|man hinh"),
    page!("display-advanced", "Advanced display settings", "advanced display|refresh rate|refresh frequency|hz|tần số quét"),
    page!("nightlight", "Night light", "blue light|night light settings"),
    page!("sound", "Sound settings", "sound|audio|speakers|microphone|âm thanh"),
    page!("apps-volume", "App volume and device preferences", "volume mixer|app volume|audio output"),
    page!("notifications", "Notifications & actions", "notification settings|action center"),
    page!("quietmomentshome", "Focus assist", "focus assist settings|do not disturb"),
    page!("powersleep", "Power & sleep", "power settings|sleep settings|screen timeout"),
    page!("batterysaver", "Battery saver", "battery settings|battery saver settings"),
    page!("storagesense", "Storage settings", "storage|disk space|storage sense"),
    page!("multitasking", "Multitasking", "snap windows|snap assist|virtual desktops"),
    page!("about", "About your PC", "about|system information|pc specs|device specifications|windows version"),
    page!("tabletmode", "Tablet mode", "tablet settings"),
    page!("remotedesktop", "Remote Desktop", "remote desktop settings|rdp"),
    page!("bluetooth", "Bluetooth & other devices", "bluetooth settings|bluetooth|devices"),
    page!("printers", "Printers & scanners", "printer settings|printer|scanner"),
    page!("mousetouchpad", "Mouse settings", "mouse|mouse speed|pointer speed"),
    page!("devices-touchpad", "Touchpad settings", "touchpad|trackpad"),
    page!("typing", "Typing settings", "typing|keyboard suggestions|autocorrect"),
    page!("usb", "USB settings", "usb"),
    page!("autoplay", "AutoPlay", "autoplay settings"),
    page!("network-status", "Network status", "network|network settings|internet settings|network and internet"),
    page!("network-wifi", "Wi-Fi settings", "wifi|wi-fi|wireless|wifi settings"),
    page!("network-ethernet", "Ethernet settings", "ethernet|lan|wired network"),
    page!("network-vpn", "VPN settings", "vpn"),
    page!("network-proxy", "Proxy settings", "proxy"),
    page!("network-airplanemode", "Airplane mode", "flight mode|airplane mode settings"),
    page!("network-mobilehotspot", "Mobile hotspot", "hotspot|mobile hotspot settings"),
    page!("personalization", "Personalization", "personalization settings|appearance"),
    page!("personalization-background", "Background settings", "wallpaper|desktop background|background"),
    page!("personalization-colors", "Colors", "color settings|dark mode|light mode|accent color|transparency effects"),
    page!("lockscreen", "Lock screen", "lock screen settings"),
    page!("themes", "Themes", "theme settings|desktop themes"),
    page!("fonts", "Fonts", "font settings|install fonts"),
    page!("personalization-start", "Start settings", "start menu|start menu settings"),
    page!("taskbar", "Taskbar settings", "taskbar|taskbar icons"),
    page!("appsfeatures", "Apps & features", "installed apps|uninstall programs|add or remove programs|apps settings"),
    page!("defaultapps", "Default apps", "default browser|default programs|file associations"),
    page!("startupapps", "Startup apps", "startup programs|startup settings"),
    page!("optionalfeatures", "Optional features", "windows optional features|optional apps"),
    page!("yourinfo", "Your info", "account settings|your account|user account"),
    page!("emailandaccounts", "Email & accounts", "email accounts|microsoft account"),
    page!("signinoptions", "Sign-in options", "sign in options|password|windows hello|pin settings"),
    page!("workplace", "Access work or school", "work account|school account"),
    page!("otherusers", "Other users", "family and other users|add user|local account"),
    page!("dateandtime", "Date & time", "date and time|time zone|clock settings"),
    page!("regionformatting", "Region", "region settings|regional format"),
    page!("regionlanguage", "Language settings", "language|display language|keyboard language|ngôn ngữ"),
    page!("speech", "Speech settings", "speech recognition|speech language"),
    page!("gaming-gamebar", "Xbox Game Bar", "game bar|game bar settings"),
    page!("gaming-gamedvr", "Captures", "game capture|recording settings|game dvr"),
    page!("gaming-gamemode", "Game Mode", "game mode settings|gaming settings"),
    page!("easeofaccess-display", "Ease of Access display", "accessibility settings|text size|make text bigger"),
    page!("easeofaccess-keyboard", "Accessibility keyboard", "sticky keys|filter keys|on screen keyboard"),
    page!("easeofaccess-magnifier", "Magnifier", "magnifier settings|zoom settings"),
    page!("privacy", "Privacy settings", "privacy|app permissions"),
    page!("privacy-location", "Location privacy settings", "location permissions|location settings"),
    page!("privacy-webcam", "Camera privacy settings", "camera permissions|camera settings|webcam privacy"),
    page!("privacy-microphone", "Microphone privacy settings", "microphone permissions|microphone privacy"),
    page!("privacy-backgroundapps", "Background apps", "background app settings|background permissions"),
    page!("windowsupdate", "Windows Update", "update settings|check for updates|windows updates"),
    page!("windowsupdate-history", "Update history", "windows update history"),
    page!("windowsupdate-options", "Advanced update options", "windows update advanced options"),
    page!("activation", "Activation settings", "windows activation|product key|activation"),
    page!("windowsdefender", "Windows Security", "windows defender|security settings"),
    page!("troubleshoot", "Troubleshoot settings", "troubleshooter|troubleshooting"),
    page!("recovery", "Recovery settings", "recovery|reset this pc|advanced startup"),
    page!("backup", "Backup settings", "backup|file history"),
    page!("findmydevice", "Find my device", "find device settings"),
    page!("developers", "For developers", "developer mode|developer settings"),
];

pub fn title(uri: &str) -> Option<&'static str> {
    PAGES.iter().find(|p| p.uri == uri).map(|p| p.title)
}

fn quality(page: &Page, query: &str) -> Option<u8> {
    if page.uri.eq_ignore_ascii_case(query) { return Some(0); }
    let title = page.title.to_lowercase();
    if title == query { return Some(0); }
    if page.aliases.split('|').any(|a| a == query) { return Some(1); }
    if title.starts_with(query) { return Some(2); }
    if page.aliases.split('|').any(|a| a.starts_with(query)) { return Some(3); }
    if query.split_whitespace().all(|word| title.contains(word)) { return Some(4); }
    if page.aliases.split('|').any(|a| query.split_whitespace().all(|word| a.contains(word))) { return Some(5); }
    None
}

pub fn matches(query: &str) -> Vec<String> {
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if query.chars().count() < 2 { return vec![]; }
    let mut hits: Vec<_> = PAGES.iter().filter_map(|p| quality(p, &query).map(|rank| (rank, p))).collect();
    hits.sort_by_key(|(rank, p)| (*rank, p.title.len(), p.title));
    hits.into_iter().take(12).map(|(_, p)| p.uri.to_owned()).collect()
}

pub fn rank(uri: &str, query: &str) -> Option<u8> {
    PAGES.iter().find(|p| p.uri == uri).and_then(|p| quality(p, query))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graphics_aliases() {
        for query in ["graphic settings", "Graphics Settings", "gpu settings", "  graphics   settings ", "đồ họa", "ms-settings:display-advancedgraphics"] {
            assert_eq!(matches(query).first().map(String::as_str), Some("ms-settings:display-advancedgraphics"));
        }
    }
    #[test]
    fn common_pages_and_limits() {
        for (q, uri) in [("display settings", "ms-settings:display"), ("bluetooth", "ms-settings:bluetooth"), ("windows update", "ms-settings:windowsupdate"), ("settings", "ms-settings:"), ("startup apps", "ms-settings:startupapps")] {
            assert_eq!(matches(q).first().map(String::as_str), Some(uri));
        }
        assert!(matches(" ").is_empty());
        assert!(matches("a").is_empty());
        assert!(matches("zzzznotapage").is_empty());
        assert!(matches("settings").len() <= 12);
        assert!(PAGES.iter().all(|p| title(p.uri) == Some(p.title)));
        let unique: std::collections::HashSet<_> = PAGES.iter().map(|p| p.uri).collect();
        assert_eq!(unique.len(), PAGES.len());
    }
}
