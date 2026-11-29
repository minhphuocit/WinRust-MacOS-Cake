//! Clipboard text only; called exclusively by explicit copy/cut/paste actions.
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::Foundation::HWND;
const CF_UNICODETEXT: u32=13;
type Handle=*mut c_void;
#[link(name="user32")]
unsafe extern "system" {
    fn OpenClipboard(h: HWND)->i32;
    fn CloseClipboard()->i32;
    fn EmptyClipboard()->i32;
    fn GetClipboardData(format:u32)->Handle;
    fn SetClipboardData(format:u32, data:Handle)->Handle;
}
#[link(name="kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags:u32,bytes:usize)->Handle;
    fn GlobalFree(h:Handle)->Handle;
    fn GlobalLock(h:Handle)->Handle;
    fn GlobalUnlock(h:Handle)->i32;
    fn GlobalSize(h:Handle)->usize;
}
struct Clipboard;
impl Drop for Clipboard {fn drop(&mut self){unsafe{CloseClipboard();}}}
fn open(h:HWND)->Option<Clipboard>{if unsafe{OpenClipboard(h)}!=0 {Some(Clipboard)}else{None}}
pub fn copy(h:HWND,text:&[u16])->bool{
    if text.is_empty(){return false;}
    unsafe{
        let mem=GlobalAlloc(2,(text.len()+1)*2);
        if mem.is_null(){return false;}
        let ptr=GlobalLock(mem).cast::<u16>();
        if ptr.is_null(){GlobalFree(mem);return false;}
        std::ptr::copy_nonoverlapping(text.as_ptr(),ptr,text.len()); *ptr.add(text.len())=0;
        GlobalUnlock(mem);
        let Some(_clip)=open(h) else {GlobalFree(mem);return false;};
        if EmptyClipboard()==0 || SetClipboardData(CF_UNICODETEXT,mem)==null_mut(){GlobalFree(mem);false}else{true}
    }
}
pub fn paste(h:HWND)->Option<Vec<u16>>{
    let _clip=open(h)?;
    unsafe{
        let mem=GetClipboardData(CF_UNICODETEXT);
        if mem.is_null(){return None;}
        let n=(GlobalSize(mem)/2).min(8192);
        if n==0{return None;}
        let ptr=GlobalLock(mem).cast::<u16>();
        if ptr.is_null(){return None;}
        let s=std::slice::from_raw_parts(ptr,n);
        let end=s.iter().position(|&c|c==0).unwrap_or(n);
        let result=s[..end].to_vec();
        GlobalUnlock(mem);Some(result)
    }
}
