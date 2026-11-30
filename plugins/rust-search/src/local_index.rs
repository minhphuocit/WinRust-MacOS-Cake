//! Bounded, read-only, permission-respecting index. No raw volume access or service.
use std::{collections::{HashSet,VecDeque}, fs, os::windows::fs::MetadataExt, path::{Path,PathBuf}, sync::{Mutex,OnceLock,atomic::Ordering}, time::{Duration,Instant}};
use windows_sys::Win32::{Storage::FileSystem::{GetLogicalDrives,GetDriveTypeW,FILE_ATTRIBUTE_REPARSE_POINT},UI::{Shell::ShellExecuteW,WindowsAndMessaging::SW_SHOWNORMAL}};
const CAP:usize=100_000;
const RESULT_CAP:usize=200;
struct Index { dirs:VecDeque<PathBuf>, active:Option<fs::ReadDir>, entries:Vec<(String,String)>, seen:HashSet<PathBuf>, visited:usize, mft:super::mft_index::MftIndex }
fn roots()->VecDeque<PathBuf>{
 let mut r=VecDeque::new();
 for (var,sub) in [("APPDATA",r"Microsoft\Windows\Start Menu\Programs"),("ProgramData",r"Microsoft\Windows\Start Menu\Programs"),("USERPROFILE","Desktop"),("USERPROFILE","Documents"),("USERPROFILE","Downloads"),("USERPROFILE","Pictures"),("USERPROFILE","Music"),("USERPROFILE","Videos"),("USERPROFILE","")]{if let Some(p)=std::env::var_os(var){r.push_back(PathBuf::from(p).join(sub));}}
 if std::env::args().any(|a|a=="--all-drives") {let mask=unsafe{GetLogicalDrives()};for i in 0..26 {if mask&(1<<i)!=0 {let p=format!("{}:\\",(b'A'+i) as char);let w:Vec<u16>=p.encode_utf16().chain([0]).collect();if unsafe{GetDriveTypeW(w.as_ptr())}==3 {r.push_back(PathBuf::from(p));}}}}
 r
}
fn skipped(p:&Path)->bool{p.file_name().and_then(|s|s.to_str()).is_some_and(|s|matches!(s.to_ascii_lowercase().as_str(),"$recycle.bin"|"system volume information"|"windows"|"appdata"|".git"|"node_modules"|"target"))}
impl Index {
 fn new()->Self{Self{dirs:roots(),active:None,entries:vec![],seen:HashSet::new(),visited:0,mft:super::mft_index::MftIndex::new()}}
 fn advance(&mut self,seq:u64){let start=Instant::now();while self.visited<CAP && self.entries.len()<CAP && start.elapsed()<Duration::from_millis(1200) && super::QUERY_SEQ.load(Ordering::SeqCst)==seq {
  if self.active.is_none(){let Some(dir)=self.dirs.pop_front()else{break};if !self.seen.insert(dir.clone())||skipped(&dir){continue;}let Ok(m)=fs::symlink_metadata(&dir)else{continue};if m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{continue;}self.active=fs::read_dir(dir).ok();continue;}
  let Some(e)=self.active.as_mut().and_then(Iterator::next)else{self.active=None;continue};self.visited+=1;
  let Ok(e)=e else{continue};let p=e.path();if skipped(&p){continue;}let Ok(m)=fs::symlink_metadata(&p)else{continue};if m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{continue;}let Some(path)=p.to_str()else{continue};let name=e.file_name().to_string_lossy().to_lowercase();self.entries.push((name,path.to_owned()));if m.is_dir()&&self.dirs.len()<CAP{self.dirs.push_back(p);}
 }}
}
static INDEX:OnceLock<Mutex<Index>>=OnceLock::new();
pub fn query(q:&str,seq:u64)->(Vec<String>,bool){let q=q.trim().to_lowercase();if q.is_empty(){return (vec![],false);}let lock=INDEX.get_or_init(||Mutex::new(Index::new()));let mut idx=loop{if super::QUERY_SEQ.load(Ordering::SeqCst)!=seq{return (vec![],false);}match lock.try_lock(){Ok(g)=>break g,Err(std::sync::TryLockError::WouldBlock)=>std::thread::sleep(Duration::from_millis(10)),Err(_)=>return (vec![],false)}};idx.advance(seq);let mut hits=Vec::new();let mut seen=HashSet::new();for (name,p) in &idx.entries {if name.contains(&q)&&seen.insert(p.to_lowercase()){hits.push(p.clone());if hits.len()>=RESULT_CAP{break;}}}let mft_more=idx.mft.advance(seq);for p in idx.mft.hits(&q,seq,RESULT_CAP.saturating_sub(hits.len())) {if seen.insert(p.to_lowercase()){hits.push(p);}}let more=(mft_more||idx.visited<CAP&&idx.entries.len()<CAP&&(idx.active.is_some()||!idx.dirs.is_empty()))&&hits.len()<RESULT_CAP;(hits,more)}
pub fn reveal(path:&str){use std::os::windows::process::CommandExt;let Some(root)=std::env::var_os("SystemRoot")else{return};let _=std::process::Command::new(PathBuf::from(root).join("explorer.exe")).raw_arg(format!("/select,\"{path}\"")).spawn();}
pub fn windows_search(q:&str){let encoded:String=q.bytes().map(|b|if b.is_ascii_alphanumeric(){(b as char).to_string()}else{format!("%{b:02X}")}).collect::<Vec<_>>().concat();let uri:Vec<u16>=format!("search-ms:query={encoded}").encode_utf16().chain([0]).collect();let open:Vec<u16>="open".encode_utf16().chain([0]).collect();unsafe{ShellExecuteW(std::ptr::null_mut(),open.as_ptr(),uri.as_ptr(),std::ptr::null(),std::ptr::null(),SW_SHOWNORMAL);}}

// Fast bounded Start Menu lookup; cache lives only for this Search process.
static APPS: OnceLock<Vec<String>> = OnceLock::new();
pub fn quick_apps(q: &str, seq: u64) -> Vec<String> {
    let apps = APPS.get_or_init(|| {
        let mut dirs = VecDeque::new();
        for var in ["APPDATA", "ProgramData"] {
            if let Some(root) = std::env::var_os(var) {
                dirs.push_back(PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"));
            }
        }
        let start = Instant::now();
        let mut paths = Vec::new();
        let mut count = 0;
        while let Some(dir) = dirs.pop_front() {
            if count >= 4096 || start.elapsed() >= Duration::from_millis(250) { break; }
            let Ok(meta) = fs::symlink_metadata(&dir) else { continue; };
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 { continue; }
            let Ok(read) = fs::read_dir(dir) else { continue; };
            for entry in read.flatten() {
                count += 1;
                if count >= 4096 || start.elapsed() >= Duration::from_millis(250) { break; }
                let path = entry.path();
                let Ok(meta) = fs::symlink_metadata(&path) else { continue; };
                if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 { continue; }
                if meta.is_dir() { dirs.push_back(path); }
                else if let Some(p) = path.to_str() { if super::is_app(p) { paths.push(p.to_owned()); } }
            }
        }
        paths
    });
    if super::QUERY_SEQ.load(Ordering::SeqCst) != seq { return vec![]; }
    let q_lower = q.trim().to_lowercase();
    ranked(q, apps.iter().filter(|p| p.rsplit('\\').next().unwrap_or(p).to_lowercase().contains(&q_lower)).cloned())
}

pub fn ranked(q: &str, paths: impl IntoIterator<Item = String>) -> Vec<String> {
    let query = q.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let mut seen = HashSet::new();
    let mut apps = HashSet::new();
    let mut results: Vec<String> = paths.into_iter().filter(|p| {
        if !seen.insert(p.to_lowercase()) { return false; }
        !super::is_app(p) || apps.insert(p.rsplit('\\').next().unwrap_or(p).to_lowercase())
    }).collect();
    results.sort_by_cached_key(|p| {
        if let Some(title) = super::settings_catalog::title(p) {
            let quality = super::settings_catalog::rank(p, &query).unwrap_or(6);
            // Exact Settings names and aliases precede apps; partial pages stay below exact apps.
            return (0u8, quality, title.len(), title.to_lowercase());
        }
        let name = p.rsplit('\\').next().unwrap_or(p).to_lowercase();
        let title = name.strip_suffix(".lnk").unwrap_or(&name);
        let quality = if title == query { 0 } else if title.starts_with(&query) { 1 } else if title.split_whitespace().any(|word| word == query) { 2 } else { 3 };
        (if super::is_app(p) { 0u8 } else { 1u8 }, quality, title.len(), name)
    });
    results.truncate(RESULT_CAP);
    results
}

#[cfg(test)]
mod quick_tests {
    use super::*;
    #[test]
    fn settings_precede_files() {
        let file = r"C:\Users\A\Documents\graphic settings.txt".to_owned();
        let page = "ms-settings:display-advancedgraphics".to_owned();
        assert_eq!(ranked("graphic settings", [file.clone(), page.clone()]), vec![page, file]);
    }
    #[test]
    fn apps_precede_folders_and_duplicate_shortcuts_collapse() {
        let a = r"C:\Users\A\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Windows PowerShell.lnk".to_string();
        let b = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Windows PowerShell.lnk".to_string();
        let c = r"C:\Users\A\Documents\Windows PowerShell".to_string();
        let out = ranked("powershell", [c.clone(), a.clone(), b]);
        assert_eq!(out, vec![a, c]);
    }
}
