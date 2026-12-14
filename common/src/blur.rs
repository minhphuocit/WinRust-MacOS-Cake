//! DWM glass for short-lived Run/Search cards. No wallpaper capture, custom GPU
//! device, layered-window opacity, or permanent texture. Accent is best-effort.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::Cell,ptr::null_mut,mem::{size_of,zeroed}};
use windows_sys::Win32::{Foundation::*,Graphics::{Gdi::*,Dwm::*},UI::Controls::MARGINS};
#[repr(C)] struct Accent { state:i32,flags:i32,color:u32,animation:i32 }
#[repr(C)] struct Composition { attribute:i32,data:*mut core::ffi::c_void,size:usize }
#[link(name="kernel32")] unsafe extern "system" {
    fn GetModuleHandleW(name:*const u16)->*mut core::ffi::c_void;
    fn GetProcAddress(module:*mut core::ffi::c_void,name:*const u8)->*mut core::ffi::c_void;
}
thread_local!{ static LIVE:Cell<bool>=const{Cell::new(false)}; }
pub fn live()->bool{LIVE.get()}
// Accent gradient uses AABBGGRR; 51/255 is 20% tint, not a blur radius.
const TINT_ALPHA:u32=51;
const TINT:u32=(TINT_ALPHA<<24)|0x00201c18;
unsafe fn accent(h:HWND,state:i32,color:u32)->bool {
    let name:[u16;11]=[117,115,101,114,51,50,46,100,108,108,0];
    let module=GetModuleHandleW(name.as_ptr());
    if module.is_null(){return false;}
    let proc=GetProcAddress(module,b"SetWindowCompositionAttribute\0".as_ptr());
    if proc.is_null(){return false;}
    let apply:unsafe extern "system" fn(HWND,*mut Composition)->i32=std::mem::transmute(proc);
    let mut a=Accent{state,flags:0,color,animation:0};
    let mut d=Composition{attribute:19,data:(&mut a as *mut Accent).cast(),size:size_of::<Accent>()};
    apply(h,&mut d)!=0
}
pub unsafe fn disable(h:HWND){
    LIVE.set(false);
    let _=accent(h,0,0);
    let none=1i32;let _=DwmSetWindowAttribute(h,38,&none as *const _ as _,4);
    let m=MARGINS{cxLeftWidth:0,cxRightWidth:0,cyTopHeight:0,cyBottomHeight:0};
    let _=DwmExtendFrameIntoClientArea(h,&m);
}
pub unsafe fn enable(h:HWND){
    if h.is_null(){return;}
    disable(h);
    if std::env::args().any(|a|a=="--solid") || std::env::var_os("CAKETOOLS_SOLID").as_deref()==Some(std::ffi::OsStr::new("1")){return;}
    let mut composing=0;
    if DwmIsCompositionEnabled(&mut composing)<0 || composing==0{return;}
    let glass=MARGINS{cxLeftWidth:-1,cxRightWidth:-1,cyTopHeight:-1,cyBottomHeight:-1};
    if DwmExtendFrameIntoClientArea(h,&glass)<0{return;}
    // Acrylic accent works on more recent Win11 versions than legacy state 3.
    // Its exact tint/blur is controlled by Windows and can be ignored by a build.
    let auto=0i32;let _=DwmSetWindowAttribute(h,38,&auto as *const _ as _,4);
    let mut accepted=accent(h,4,TINT);
    if !accepted {
        // Documented Win11 22H2+ transient backdrop (system acrylic).
        let _=accent(h,0,0);
        let transient=3i32;
        accepted=DwmSetWindowAttribute(h,38,&transient as *const _ as _,4)>=0;
    }
    if accepted {LIVE.set(true);}else{disable(h);}
}
/// One temporary DIB for this paint. Caller restores selection and deletes it.
pub unsafe fn buffer(dc:HDC,w:i32,h:i32)->(HBITMAP,*mut u32){
    if w<=0||h<=0{return(null_mut(),null_mut());}
    if !live(){return(CreateCompatibleBitmap(dc,w,h),null_mut());}
    let mut bi:BITMAPINFO=zeroed();bi.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth=w;bi.bmiHeader.biHeight=-h;bi.bmiHeader.biPlanes=1;bi.bmiHeader.biBitCount=32;bi.bmiHeader.biCompression=BI_RGB;
    let mut bits=null_mut();let b=CreateDIBSection(dc,&bi,DIB_RGB_COLORS,&mut bits,null_mut(),0);
    (b,bits.cast())
}
// Transparent black exposes DWM. Other pixels (text, selection, icons) stay
// opaque. Non-black text shadows prevent unreadable white text on bright glass.
fn alpha(p:u32)->u32{if p&0xffffff==0{0}else{p|0xff000000}}
pub unsafe fn present(target:HDC,src:HDC,bits:*mut u32,w:i32,h:i32){
    if !bits.is_null()&&w>0&&h>0{
        GdiFlush();
        if let Some(n)=(w as usize).checked_mul(h as usize){for p in std::slice::from_raw_parts_mut(bits,n){*p=alpha(*p);}}
    }
    BitBlt(target,0,0,w,h,src,0,0,SRCCOPY);
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn glass_alpha(){assert_eq!(alpha(0xff000000),0);assert_eq!(alpha(0),0);assert_eq!(alpha(0x112233),0xff112233);assert_eq!(alpha(0x010101),0xff010101);}
    #[test]fn tint_is_twenty_percent(){assert_eq!(TINT>>24,51);}
}
