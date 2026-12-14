//! Bounded read-only streaming search. No raw volume access, persistent index, or service.
use std::{collections::{HashSet,VecDeque}, fs, os::windows::fs::MetadataExt, path::{Path,PathBuf}, sync::atomic::Ordering, time::{Duration,Instant}};
use windows_sys::Win32::{Storage::FileSystem::{GetLogicalDrives,GetDriveTypeW,FILE_ATTRIBUTE_REPARSE_POINT},UI::{Shell::ShellExecuteW,WindowsAndMessaging::SW_SHOWNORMAL}};
const RESULT_CAP:usize=80;
const MAX_DEPTH:usize=24;
const MAX_VISITS:usize=60_000;
const MAX_PATH_BYTES:usize=4096;
fn app_roots()->VecDeque<PathBuf>{
    ["APPDATA","ProgramData"].iter().filter_map(|v|std::env::var_os(v)).map(|p|PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs")).collect()
}
fn roots(all:bool)->VecDeque<PathBuf>{
    let mut r=app_roots();
    if let Some(p)=std::env::var_os("USERPROFILE") {
        let p=PathBuf::from(p);
        for sub in ["Desktop","Documents","Downloads","Pictures","Music","Videos"] {r.push_back(p.join(sub));}
        r.push_back(p);
    }
    if all {let mask=unsafe{GetLogicalDrives()};for i in 0..26 {if mask&(1<<i)!=0 {let p=format!("{}:\\",(b'A'+i) as char);let w:Vec<u16>=p.encode_utf16().chain([0]).collect();if unsafe{GetDriveTypeW(w.as_ptr())}==3 {r.push_back(PathBuf::from(p));}}}}
    r
}
fn skipped(p:&Path)->bool{p.file_name().and_then(|s|s.to_str()).is_some_and(|s|matches!(s.to_ascii_lowercase().as_str(),"$recycle.bin"|"system volume information"|"windows"|"appdata"|".git"|"node_modules"|"target"))}
fn current(seq:u64)->bool {super::QUERY_SEQ.load(Ordering::SeqCst)==seq}
fn open_dir(p:&Path)->Option<fs::ReadDir>{
    if skipped(p){return None;}
    let m=fs::symlink_metadata(p).ok()?;
    if m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{return None;}
    fs::read_dir(p).ok()
}
// Only a stack of directory iterators and matching paths is retained. A new query
// drops the old state, and F5 continues the current scan. Limits are explicit.
pub struct Scan { q:String, roots:VecDeque<PathBuf>, stack:Vec<fs::ReadDir>, hits:Vec<String>, visited:usize, complete:bool }
impl Scan {
    pub fn new(q:&str,all:bool)->Self {Self::with_roots(q,roots(all))}
    fn with_roots(q:&str,roots:VecDeque<PathBuf>)->Self {Self{q:q.trim().to_lowercase(),roots,stack:vec![],hits:vec![],visited:0,complete:false}}
    pub fn matches(&self,q:&str)->bool {self.q==q.trim().to_lowercase()}
    pub fn advance(&mut self,seq:u64,ms:u64)->(Vec<String>,bool){
        let start=Instant::now();
        while !self.complete && current(seq) && start.elapsed()<Duration::from_millis(ms) {
            if self.visited>=MAX_VISITS || self.hits.len()>=RESULT_CAP {self.complete=true;break;}
            if self.stack.is_empty() {
                let Some(dir)=self.roots.pop_front() else {self.complete=true;break;};
                if let Some(rd)=open_dir(&dir){self.stack.push(rd);} continue;
            }
            let Some(e)=self.stack.last_mut().and_then(Iterator::next) else {self.stack.pop();continue;};
            self.visited+=1;
            let Ok(e)=e else{continue;};let p=e.path();
            if skipped(&p){continue;}
            let Ok(m)=fs::symlink_metadata(&p) else{continue;};
            if m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{continue;}
            if let Some(path)=p.to_str(){if path.len()<=MAX_PATH_BYTES && e.file_name().to_string_lossy().to_lowercase().contains(&self.q) && !self.hits.iter().any(|x|x.eq_ignore_ascii_case(path)){self.hits.push(path.to_owned());}}
            if m.is_dir() && self.stack.len()<MAX_DEPTH {if let Some(rd)=fs::read_dir(&p).ok(){self.stack.push(rd);}}
        }
        if self.complete {self.stack.clear();self.roots.clear();}
        (self.hits.clone(),!self.complete)
    }
}
pub fn quick_apps(q:&str,seq:u64)->Vec<String>{
    let mut scan=Scan::with_roots(q,app_roots());
    let (hits,_)=scan.advance(seq,200);
    ranked(q,hits.into_iter().filter(|p|super::is_app(p)))
}
pub fn reveal(path:&str){use std::os::windows::process::CommandExt;let Some(root)=std::env::var_os("SystemRoot")else{return};let _=std::process::Command::new(PathBuf::from(root).join("explorer.exe")).raw_arg(format!("/select,\"{path}\"")).spawn();}
pub fn windows_search(q:&str){let encoded:String=q.bytes().map(|b|if b.is_ascii_alphanumeric(){(b as char).to_string()}else{format!("%{b:02X}")}).collect::<Vec<_>>().concat();let uri:Vec<u16>=format!("search-ms:query={encoded}").encode_utf16().chain([0]).collect();let open:Vec<u16>="open".encode_utf16().chain([0]).collect();unsafe{ShellExecuteW(std::ptr::null_mut(),open.as_ptr(),uri.as_ptr(),std::ptr::null(),std::ptr::null(),SW_SHOWNORMAL);}}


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

#[cfg(test)]
mod scan_tests {
    use super::*;
    #[test]fn bounded_stream_and_cancellation(){
        let root=std::env::temp_dir().join(format!("cake-scan-{}",std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("one-match.txt"),b"").unwrap();
        fs::write(root.join("other.txt"),b"").unwrap();
        let mut scan=Scan::with_roots("match",VecDeque::from([root.clone()]));
        let seq=super::super::QUERY_SEQ.load(Ordering::SeqCst);
        assert!(scan.advance(seq.wrapping_add(1),100).0.is_empty());
        let mut result=vec![];
        for _ in 0..10 {let (hits,more)=scan.advance(seq,100);result=hits;if !more{break;}}
        assert_eq!(result.len(),1);assert!(result[0].ends_with("one-match.txt"));
        drop(scan);fs::remove_dir_all(root).unwrap();
    }
}
