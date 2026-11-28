//! Read-only NTFS metadata enumeration through FSCTL_ENUM_USN_DATA (USN_RECORD_V2).
//! No journal creation, raw-sector reads, privilege changes, or elevation requests.
use std::{collections::{HashMap, VecDeque}, ffi::c_void, fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::atomic::Ordering, time::{Duration, Instant}};
use windows_sys::Win32::Storage::FileSystem::{GetLogicalDrives, GetDriveTypeW};
const ENUM_USN: u32 = 0x0009_00b3;
const LIMIT: usize = 500_000;
const NAME_BUDGET: usize = 48 * 1024 * 1024;
const REPARSE: u32 = 0x400;
const ROOT_ID: u64 = 5;
const ID_MASK: u64 = 0x0000_ffff_ffff_ffff;
#[repr(C)]
struct EnumData { start: u64, low: i64, high: i64 }
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, disposition: u32, flags: u32, template: *mut c_void) -> *mut c_void;
    fn DeviceIoControl(handle: *mut c_void, code: u32, input: *const c_void, input_size: u32, output: *mut c_void, output_size: u32, returned: *mut u32, overlapped: *mut c_void) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetLastError() -> u32;
}
struct VolumeHandle(isize);
impl Drop for VolumeHandle { fn drop(&mut self) { unsafe { CloseHandle(self.0 as *mut c_void); } } }
#[derive(Debug)]
struct Record { parent: u64, name: String, folded: String, attrs: u32 }
fn u16at(b: &[u8], p: usize) -> Option<u16> { Some(u16::from_le_bytes(b.get(p..p+2)?.try_into().ok()?)) }
fn u32at(b: &[u8], p: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(p..p+4)?.try_into().ok()?)) }
fn u64at(b: &[u8], p: usize) -> Option<u64> { Some(u64::from_le_bytes(b.get(p..p+8)?.try_into().ok()?)) }
fn record(b: &[u8]) -> Option<(u64, Record)> {
    if b.len() < 60 || u16at(b,4)? != 2 { return None; }
    let len = u16at(b,56)? as usize; let off = u16at(b,58)? as usize;
    if len == 0 || len % 2 != 0 || off < 60 || off % 2 != 0 { return None; }
    let name = String::from_utf16(&b.get(off..off.checked_add(len)?)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0],c[1]])).collect::<Vec<_>>()).ok()?;
    if name == "." || name == ".." || name.chars().any(|c| matches!(c,'\\'|'/'|':'|'\0')) { return None; }
    Some((u64at(b,8)?,Record { parent:u64at(b,16)?, folded:name.to_lowercase(), name, attrs:u32at(b,52)? }))
}
fn skipped(name: &str) -> bool { matches!(name.to_ascii_lowercase().as_str(), "$recycle.bin"|"system volume information"|"windows"|"appdata"|".git"|"node_modules"|"target") }
fn path_of(records: &HashMap<u64,Record>, drive: char, mut id: u64) -> Option<PathBuf> {
    let mut names = Vec::new();
    for _ in 0..128 {
        if id & ID_MASK == ROOT_ID {
            let mut p = PathBuf::from(format!("{drive}:\\"));
            for name in names.into_iter().rev() { p.push(name); }
            return Some(p);
        }
        let r = records.get(&id)?;
        if r.attrs & REPARSE != 0 || skipped(&r.name) { return None; }
        names.push(r.name.as_str()); id = r.parent;
    }
    None
}
// Never expose an unverified result from metadata alone; don't follow reparse points.
fn accessible(p: &Path) -> bool {
    for (i,part) in p.ancestors().enumerate() {
        if part.as_os_str().is_empty() { continue; }
        match fs::symlink_metadata(part) { Ok(m) if m.file_attributes() & REPARSE == 0 => { if i>0 && fs::read_dir(part).is_err() { return false; } }, _ => return false }
    }
    true
}
struct Volume { drive: char, records: HashMap<u64,Record>, handle: Option<VolumeHandle>, cursor: u64 }
pub struct MftIndex { pending: VecDeque<char>, volumes: Vec<Volume>, total: usize, bytes: usize, notes: Vec<String> }
impl MftIndex {
    pub fn new() -> Self {
        let mut pending = VecDeque::new();
        if std::env::args().any(|a|a=="--all-drives") && !std::env::args().any(|a|a=="--no-mft") {
            let mask = unsafe { GetLogicalDrives() };
            for i in 0..26 { if mask & (1<<i) != 0 { let d=(b'A'+i) as char; let w:Vec<u16>=format!("{d}:\\").encode_utf16().chain([0]).collect(); if unsafe{GetDriveTypeW(w.as_ptr())}==3 { pending.push_back(d); } } }
        }
        Self {pending,volumes:vec![],total:0,bytes:0,notes:vec![]}
    }
    fn status(&self) {
        if let Ok(dir)=winrust_common::config::directory() { let _=fs::create_dir_all(&dir); let _=fs::write(dir.join("search-mft-status.txt"),format!("NTFS metadata records: {}\n{}\nLocal traversal remains enabled.\n",self.total,self.notes.join("\n"))); }
    }
    pub fn advance(&mut self, seq:u64) -> bool {
        if self.pending.is_empty() && self.volumes.last().is_none_or(|v|v.handle.is_none()) {return false;}
        let start=Instant::now(); let mut changed=false;
        while start.elapsed()<Duration::from_millis(900) && super::QUERY_SEQ.load(Ordering::SeqCst)==seq {
            if self.total>=LIMIT || self.bytes>=NAME_BUDGET {
                for v in &mut self.volumes { v.handle=None; } self.pending.clear(); self.notes.push("Memory cap reached; partial metadata index.".into()); changed=true; break;
            }
            if self.volumes.last().is_none_or(|v|v.handle.is_none()) {
                let Some(drive)=self.pending.pop_front() else{break}; changed=true;
                let path:Vec<u16>=format!(r"\\.\{drive}:").encode_utf16().chain([0]).collect();
                let h=unsafe{CreateFileW(path.as_ptr(),0x8000_0000,7,std::ptr::null(),3,0,std::ptr::null_mut())};
                if h as isize == -1 || h.is_null() { self.notes.push(format!("{drive}: metadata unavailable ({}); fallback",unsafe{GetLastError()})); continue; }
                self.volumes.push(Volume{drive,records:HashMap::new(),handle:Some(VolumeHandle(h as isize)),cursor:0});
            }
            let v=self.volumes.last_mut().unwrap(); let h=v.handle.as_ref().unwrap().0 as *mut c_void;
            let input=EnumData{start:v.cursor,low:0,high:i64::MAX}; let mut buf=vec![0u8;256*1024]; let mut got=0u32;
            let ok=unsafe{DeviceIoControl(h,ENUM_USN,(&input as *const EnumData).cast(),std::mem::size_of::<EnumData>() as u32,buf.as_mut_ptr().cast(),buf.len() as u32,&mut got,std::ptr::null_mut())};
            changed=true;
            if ok==0 { let code=unsafe{GetLastError()}; self.notes.push(format!("{}: {} records; enumeration ended ({code}){}",v.drive,v.records.len(),if code==38 {""}else{"; fallback remains available"})); v.handle=None; continue; }
            let Some(data)=buf.get(..got as usize) else {v.handle=None;continue};
            let Some(next)=u64at(data,0) else{v.handle=None;continue};
            if next<=v.cursor {v.handle=None;continue;} v.cursor=next;
            let mut pos=8;
            while pos+8<=data.len() && self.total<LIMIT && self.bytes<NAME_BUDGET {
                let len=u32at(data,pos).unwrap_or(0) as usize;
                if len<8 || len>data.len()-pos {break;}
                if let Some((id,r))=record(&data[pos..pos+len]) { if !v.records.contains_key(&id) { self.bytes+=r.name.capacity()+r.folded.capacity(); self.total+=1; v.records.insert(id,r); } }
                pos+=len;
            }
        }
        if changed {self.status();}
        !self.pending.is_empty()||self.volumes.last().is_some_and(|v|v.handle.is_some())
    }
    pub fn hits(&self,q:&str,seq:u64,limit:usize)->Vec<String> {
        let mut hits=Vec::new();
        if limit==0{return hits;}
        for v in &self.volumes {for (&id,r) in &v.records {
            if super::QUERY_SEQ.load(Ordering::SeqCst)!=seq{return hits;}
            if r.folded.contains(q) {if let Some(p)=path_of(&v.records,v.drive,id) {if accessible(&p) {if let Some(s)=p.to_str(){hits.push(s.to_owned());if hits.len()>=limit{return hits;}}}}}
        }} hits
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn parses_v2_and_rejects_truncated() {
        let mut b=vec![0;64]; b[0..4].copy_from_slice(&64u32.to_le_bytes()); b[4..6].copy_from_slice(&2u16.to_le_bytes()); b[8..16].copy_from_slice(&42u64.to_le_bytes()); b[16..24].copy_from_slice(&5u64.to_le_bytes()); b[56..58].copy_from_slice(&4u16.to_le_bytes()); b[58..60].copy_from_slice(&60u16.to_le_bytes()); b[60..64].copy_from_slice(&[65,0,66,0]);
        let (id,r)=record(&b).unwrap();assert_eq!(id,42);assert_eq!(r.folded,"ab");assert!(record(&b[..62]).is_none());
        let mut map=HashMap::new();map.insert(id,r);assert_eq!(path_of(&map,'C',id).unwrap(),PathBuf::from(r"C:\AB"));
    }
    #[test] fn rejects_bad_offsets_and_cycles(){assert!(record(&[0;64]).is_none());let mut m=HashMap::new();m.insert(42,Record{parent:42,name:"a".into(),folded:"a".into(),attrs:0});assert!(path_of(&m,'C',42).is_none());}
}
