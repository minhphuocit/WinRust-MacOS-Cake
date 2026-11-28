//! Actual compositor backdrop; never samples desktop wallpaper. No screen capture or overlay.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::Cell,ptr::null_mut,mem::{size_of,zeroed}};
use windows_sys::Win32::{Foundation::*,Graphics::{Gdi::*,Dwm::*},UI::{Controls::MARGINS,WindowsAndMessaging::*}};
#[repr(C)] struct Accent { state:i32,flags:i32,color:u32,animation:i32 }
#[repr(C)] struct Composition { attribute:i32,data:*mut core::ffi::c_void,size:usize }
#[link(name="kernel32")] unsafe extern "system" { fn GetModuleHandleW(name:*const u16)->*mut core::ffi::c_void; fn GetProcAddress(module:*mut core::ffi::c_void,name:*const u8)->*mut core::ffi::c_void; }
thread_local!{ static LIVE:Cell<bool>=const{Cell::new(false)}; }
pub fn live()->bool{LIVE.get()}
fn status(s:&str){if let std::result::Result::Ok(d)=crate::config::directory(){let _=crate::config::write_text(&d.join("explorer-blur-status.txt"),s);}}
fn mode()->String{crate::config::directory().ok().and_then(|d|crate::config::read_text(&d.join("explorer-backdrop.txt")).ok()).unwrap_or_else(||"blur".into()).trim().to_ascii_lowercase()}
fn want(mode:&str,normal:bool)->bool{normal&&matches!(mode,"acrylic"|"blur")}
pub unsafe fn enable(h:HWND){
 if h.is_null(){return;}
 let mode=mode(); let requested=want(&mode,crate::style::style()==crate::style::Style::Normal) && std::env::var_os("WINRUST_EXPLORER_BLUR").as_deref()!=Some(std::ffi::OsStr::new("0"));
 let name:Vec<u16>="user32.dll".encode_utf16().chain([0]).collect();
 let module=GetModuleHandleW(name.as_ptr());
 let proc=if module.is_null(){null_mut()}else{GetProcAddress(module,b"SetWindowCompositionAttribute\0".as_ptr())};
 let mut accepted=false;
 if !proc.is_null(){
  let apply:unsafe extern "system" fn(HWND,*mut Composition)->i32=std::mem::transmute(proc);
  let mut a=Accent{state:3,flags:0,color:0,animation:0};
  let mut d=Composition{attribute:19,data:(&mut a as *mut Accent).cast(),size:size_of::<Accent>()};
  let mut composing=0;
  if requested&&DwmIsCompositionEnabled(&mut composing)>=0&&composing!=0 {
   let glass=MARGINS{cxLeftWidth:-1,cxRightWidth:-1,cyTopHeight:-1,cyBottomHeight:-1};
   accepted=DwmExtendFrameIntoClientArea(h,&glass)>=0&&apply(h,&mut d)!=0;
  }
  if !accepted {a.state=0;a.color=0;d.data=(&mut a as *mut Accent).cast();let _=apply(h,&mut d);}
 }
 if !accepted {let m=MARGINS{cxLeftWidth:0,cxRightWidth:0,cyTopHeight:0,cyBottomHeight:0};let _=DwmExtendFrameIntoClientArea(h,&m);}
 LIVE.set(accepted);
 status(if accepted {"DWM blur accepted; dark tint 38% (premultiplied BGRA); visual verification required"}else if requested{"DWM backdrop unavailable; solid fallback"}else{"Solid backdrop selected; no wallpaper sampling"});
 RedrawWindow(h,std::ptr::null(),null_mut(),RDW_INVALIDATE|RDW_ERASE|RDW_ALLCHILDREN);
}
pub unsafe fn paint(dc:HDC,_h:HWND,r:RECT,_bg:u32){if live()&&r.right>r.left&&r.bottom>r.top{PatBlt(dc,r.left,r.top,r.right-r.left,r.bottom-r.top,BLACKNESS);}}
/// In live mode explicitly provide a BGRA DIB instead of a device-dependent bitmap.
/// Black background receives a premultiplied dark tint; nonblack GDI foreground stays opaque.
/// Native list/edit controls retain their normal opaque rendering.
pub unsafe fn buffer(dc:HDC,w:i32,h:i32)->(HBITMAP,*mut u32){
 if !live(){return(CreateCompatibleBitmap(dc,w,h),null_mut());}
 let mut bi:BITMAPINFO=zeroed();bi.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;bi.bmiHeader.biWidth=w;bi.bmiHeader.biHeight=-h;bi.bmiHeader.biPlanes=1;bi.bmiHeader.biBitCount=32;bi.bmiHeader.biCompression=BI_RGB;
 let mut bits=null_mut();let b=CreateDIBSection(dc,&bi,DIB_RGB_COLORS,&mut bits,null_mut(),0);
 (b,bits.cast())
}
// Alpha is applied after drawing, so the GDI background stays a black key.
// Tint RGB(22,24,29), opacity 97/255 (~38%). Premultiply before copying to glass.
const TINT_ALPHA:u32=97;
const fn premul(c:u32,a:u32)->u32{(c*a+127)/255}
const DARK_TINT:u32=(TINT_ALPHA<<24)|(premul(22,TINT_ALPHA)<<16)|(premul(24,TINT_ALPHA)<<8)|premul(29,TINT_ALPHA);
fn alpha(p:u32)->u32{if p&0xffffff==0{DARK_TINT}else{p|0xff000000}}
pub unsafe fn present(target:HDC,src:HDC,bits:*mut u32,w:i32,h:i32){
 if !bits.is_null()&&w>0&&h>0{GdiFlush();if let Some(n)=(w as usize).checked_mul(h as usize){for p in std::slice::from_raw_parts_mut(bits,n){*p=alpha(*p);}}}
 BitBlt(target,0,0,w,h,src,0,0,SRCCOPY);
}
#[cfg(test)]mod tests{use super::*;#[test]fn tinted_background(){assert_eq!(alpha(0xff000000),0x6108090b);assert_eq!(alpha(0),DARK_TINT);assert_eq!(alpha(0x112233),0xff112233);}#[test]fn mode_is_explicit(){assert!(want("acrylic",true));assert!(want("blur",true));assert!(!want("solid",true));assert!(!want("blur",false));}}
