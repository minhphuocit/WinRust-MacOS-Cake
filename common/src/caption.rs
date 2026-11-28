//! Per-window native custom non-client title. No injection or external overlay.
//! Supersampled traffic renderer adapted from user-provided MacTraffic v1.0.2 (GPL-3.0).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::{Cell,RefCell},mem::{size_of,zeroed},ptr::{null,null_mut}};
use windows_sys::Win32::{Foundation::*,Graphics::{Dwm::DwmSetWindowAttribute,Gdi::*},UI::{Shell::{SetWindowSubclass,RemoveWindowSubclass,DefSubclassProc},Input::KeyboardAndMouse::{TrackMouseEvent,TRACKMOUSEEVENT,TME_LEAVE,TME_NONCLIENT,SetCapture,ReleaseCapture,GetCapture},WindowsAndMessaging::*}};
const ID:usize=0x57524341;
// Enabled only by Task Manager. Settings keeps its previously accepted frame.
thread_local! { static RESERVED_TOP: Cell<i32> = const { Cell::new(0) }; }
pub fn reserve_top(dip:i32) { RESERVED_TOP.set(dip.clamp(0,160)); }
unsafe fn target_work(h:HWND, proposed:Option<RECT>)->Option<(RECT,RECT)> {
    let mon=match proposed { Some(r)=>MonitorFromRect(&r,MONITOR_DEFAULTTONEAREST),None=>MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST) };
    let mut info:MONITORINFO=zeroed();info.cbSize=size_of::<MONITORINFO>() as u32;
    if mon.is_null()||GetMonitorInfoW(mon,&mut info)==0{return None;}
    let mut work=info.rcWork;let screen=info.rcMonitor;
    work.top=work.top.max(screen.top+sc(RESERVED_TOP.get(),DPI.get()));
    if work.right<=work.left||work.bottom<=work.top{return None;}
    Some((work,screen))
}

thread_local!{static DPI:Cell<i32>=const{Cell::new(96)};static HOT:Cell<bool>=const{Cell::new(false)};static DOWN:Cell<Option<usize>>=const{Cell::new(None)};static COLORS:Cell<Option<(u32,u32)>>=const{Cell::new(None)};static ATTACHED:Cell<HWND>=const{Cell::new(null_mut())};static PIXELS:RefCell<Option<(i32,u32,bool,i32,i32,Vec<u32>)>>=const{RefCell::new(None)};}
fn enabled()->bool{std::env::var_os("WINRUST_STOCK_CAPTION").as_deref()!=Some(std::ffi::OsStr::new("1"))}
unsafe fn dpi(h:HWND)->i32{let dc=GetDC(h);if dc.is_null(){return 96;}let dpi=GetDeviceCaps(dc,LOGPIXELSX as i32).clamp(96,480);ReleaseDC(h,dc);dpi}
fn sc(n:i32,d:i32)->i32{(n*d+48)/96}
unsafe fn band(h:HWND)->Option<(RECT,i32)>{let mut wr:RECT=zeroed();let mut p=POINT{x:0,y:0};let mut cr:RECT=zeroed();if GetWindowRect(h,&mut wr)==0||ClientToScreen(h,&mut p)==0||GetClientRect(h,&mut cr)==0{return None;}let d=DPI.get();let b=RECT{left:p.x-wr.left,top:p.y-wr.top-sc(32,d),right:p.x-wr.left+cr.right,bottom:p.y-wr.top};if b.top<0||b.right<=b.left||b.bottom<=b.top{return None;}Some((b,d))}
fn dot(i:usize,x:f64,y:f64)->bool{match i{0=>x.abs()<=2.7&&y.abs()<=2.7&&((x-y).abs()<0.65||(x+y).abs()<0.65),1=>x.abs()<=3.0&&y.abs()<0.65,2=>(x.abs()<=3.0&&y.abs()<0.65)||(y.abs()<=3.0&&x.abs()<0.65),_=>false}}
fn pixels(d:i32,bg:u32,hot:bool)->(i32,i32,Vec<u32>){let (w,h)=(sc(66,d),sc(22,d));let f=d as f64/96.0;let mut out=vec![0u32;(w*h) as usize];let colors=[(255,95,87),(254,188,46),(40,200,64)];let base=(bg&255,(bg>>8)&255,(bg>>16)&255);for y in 0..h{for x in 0..w{let(mut rr,mut gg,mut bb)=(0,0,0);for sy in 0..4{for sx in 0..4{let xx=(x as f64+(sx as f64+0.5)/4.0)/f;let yy=(y as f64+(sy as f64+0.5)/4.0)/f;let mut c=base;for (i,&rgb) in colors.iter().enumerate(){let dx=xx-11.0-22.0*i as f64;let dy=yy-11.0;if dx*dx+dy*dy<=36.0{c=if hot&&dot(i,dx,dy){(40,40,40)}else{rgb};break;}}rr+=c.0;gg+=c.1;bb+=c.2;}}out[(y*w+x) as usize]=0xff000000|((rr+8)/16)<<16|((gg+8)/16)<<8|((bb+8)/16);}}(w,h,out)}
// Own every non-client pixel, not just the caption strip. Do not repaint the client.
unsafe fn paint(h:HWND)->bool {
    if IsIconic(h)!=0{return true;}
    let Some((b,d))=band(h)else{return false;};
    let mut wr:RECT=zeroed();let mut cr:RECT=zeroed();
    if GetWindowRect(h,&mut wr)==0||GetClientRect(h,&mut cr)==0{return false;}
    let (ww,wh)=(wr.right-wr.left,wr.bottom-wr.top);
    let cb=(b.bottom+cr.bottom).clamp(b.bottom,wh.max(b.bottom));
    let dc=GetWindowDC(h);if dc.is_null(){return false;}
    let (bg,fg)=COLORS.get().unwrap_or_else(||{let p=crate::style::pal();(p.bg,p.text)});
    let saved=SaveDC(dc);
    if saved==0 {ReleaseDC(h,dc);return false;}
    ExcludeClipRect(dc,b.left,b.bottom,b.right,cb);
    let br=CreateSolidBrush(bg);
    if !br.is_null(){FillRect(dc,&RECT{left:0,top:0,right:ww,bottom:wh},br);DeleteObject(br);}
    let hot=HOT.get();
    PIXELS.with(|cache|{let mut cache=cache.borrow_mut();
        if !cache.as_ref().is_some_and(|v|v.0==d&&v.1==bg&&v.2==hot){let(w,hh,p)=pixels(d,bg,hot);*cache=Some((d,bg,hot,w,hh,p));}
        if let Some((_,_,_,w,hh,p))=cache.as_ref(){let x=b.left+sc(7,d);let y=b.top+(b.bottom-b.top-*hh)/2;
            let mut bi:BITMAPINFO=zeroed();bi.bmiHeader.biSize=size_of::<BITMAPINFOHEADER>() as u32;bi.bmiHeader.biWidth=*w;bi.bmiHeader.biHeight=-*hh;bi.bmiHeader.biPlanes=1;bi.bmiHeader.biBitCount=32;bi.bmiHeader.biCompression=BI_RGB;
            StretchDIBits(dc,x,y,*w,*hh,0,0,*w,*hh,p.as_ptr().cast(),&bi,DIB_RGB_COLORS,SRCCOPY);
        }
    });
    let face:Vec<u16>=crate::style::ui_face().encode_utf16().chain([0]).collect();
    let f=CreateFontW(-sc(13,d),0,0,0,400,0,0,0,1,0,0,5,0,face.as_ptr());
    if !f.is_null(){let old=SelectObject(dc,f);let mut title=[0u16;512];let n=GetWindowTextW(h,title.as_mut_ptr(),title.len() as i32);let mut r=RECT{left:b.left+sc(84,d),right:b.right-sc(84,d),..b};if r.right>r.left&&n>0{SetBkMode(dc,TRANSPARENT as i32);SetTextColor(dc,fg);DrawTextW(dc,title.as_ptr(),n,&mut r,DT_CENTER|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|DT_NOPREFIX);}if !old.is_null(){SelectObject(dc,old);}DeleteObject(f);}
    RestoreDC(dc,saved);ReleaseDC(h,dc);true
}
unsafe fn coords(h:HWND,lp:LPARAM)->Option<(i32,i32,RECT,i32)>{let(b,d)=band(h)?;let mut wr:RECT=zeroed();if GetWindowRect(h,&mut wr)==0{return None;}Some((lp as i16 as i32-wr.left,(lp>>16) as i16 as i32-wr.top,b,d))}
fn hit(x:i32,y:i32,b:RECT,d:i32)->Option<usize>{let f=d as f64/96.0;let xx=(x-b.left-sc(7,d)) as f64/f;let yy=(y-b.top-(b.bottom-b.top)/2) as f64/f;(0..3).find(|i|(xx-11.0-22.0*(*i as f64)).powi(2)+yy.powi(2)<=49.0)}
unsafe fn hover(h:HWND,v:bool){if HOT.replace(v)!=v{let _=paint(h);}}
unsafe fn act(h:HWND,i:usize){match i{0=>{PostMessageW(h,WM_CLOSE,0,0);},1=>{ShowWindow(h,SW_MINIMIZE);},2=>{ShowWindow(h,if IsZoomed(h)!=0{SW_RESTORE}else{SW_MAXIMIZE});},_=>{}}}
unsafe fn finish_click(h:HWND,screen:POINT){let i=DOWN.replace(None);if GetCapture()==h{ReleaseCapture();}let mut wr:RECT=zeroed();if GetWindowRect(h,&mut wr)!=0{if let Some((b,d))=band(h){let over=hit(screen.x-wr.left,screen.y-wr.top,b,d);hover(h,over.is_some());if over==i{if let Some(i)=i{act(h,i);}}}}}
unsafe extern "system" fn sub(h:HWND,m:u32,w:WPARAM,l:LPARAM,_:usize,_:usize)->LRESULT{match m{
 WM_GETMINMAXINFO if RESERVED_TOP.get()>0 && l!=0=>{
    // Run the application's handler first, then enforce the final bounds here.
    let ret=DefSubclassProc(h,m,w,l);
    if let Some((work,screen))=target_work(h,None){let mm=&mut *(l as *mut MINMAXINFO);
        mm.ptMaxPosition=POINT{x:work.left-screen.left,y:work.top-screen.top};
        mm.ptMaxSize=POINT{x:work.right-work.left,y:work.bottom-work.top};
        mm.ptMinTrackSize.x=mm.ptMinTrackSize.x.min(mm.ptMaxSize.x);
        mm.ptMinTrackSize.y=mm.ptMinTrackSize.y.min(mm.ptMaxSize.y);
    }ret
 },
 WM_NCCALCSIZE=>{
    if l==0{return DefSubclassProc(h,m,w,l);}
    let proposed=if w!=0{(*(l as *const NCCALCSIZE_PARAMS)).rgrc[0]}else{*(l as *const RECT)};
    let _=DefSubclassProc(h,m,w,l);
    let r=if w!=0{&mut (*(l as *mut NCCALCSIZE_PARAMS)).rgrc[0]}else{&mut *(l as *mut RECT)};
    // Windows keeps its normal resize border. In a maximized window the client stays in the target monitor work area.
    if IsZoomed(h)!=0 {let mon=MonitorFromRect(&proposed,MONITOR_DEFAULTTONEAREST);let mut info:MONITORINFO=zeroed();info.cbSize=size_of::<MONITORINFO>() as u32;
        if !mon.is_null()&&GetMonitorInfoW(mon,&mut info)!=0{let a=info.rcWork;let clipped=RECT{left:proposed.left.max(a.left),top:proposed.top.max(a.top),right:proposed.right.min(a.right),bottom:proposed.bottom.min(a.bottom)};if clipped.right>clipped.left&&clipped.bottom>clipped.top{*r=clipped;}}
    }
    // A floating Finder is not necessarily registered as an AppBar. Keep the
    // caption below its reserved band even if the OS maximizes the outer frame
    // to the physical monitor rather than the work area.
    if RESERVED_TOP.get()>0 && (IsZoomed(h)!=0 || (GetWindowLongPtrW(h,GWL_STYLE)&WS_MAXIMIZE as isize)!=0) {
        if let Some((work,_))=target_work(h,Some(proposed)) {
            let clipped=RECT{left:proposed.left.max(work.left),top:proposed.top.max(work.top),right:proposed.right.min(work.right),bottom:proposed.bottom.min(work.bottom)};
            if clipped.right>clipped.left&&clipped.bottom>clipped.top{*r=clipped;}
        }
    }
    r.top=(r.top+sc(32,DPI.get())).min(r.bottom);0
 },
 // Do not let the default window procedure paint a light border underneath our caption.
 WM_NCPAINT=>{if paint(h){0}else{DefSubclassProc(h,m,w,l)}},
 WM_NCACTIVATE=>{let r=DefSubclassProc(h,m,w,-1);let _=paint(h);r},
 WM_SETTEXT=>{let r=DefSubclassProc(h,m,w,l);let _=paint(h);r},
 WM_WINDOWPOSCHANGED=>{let r=DefSubclassProc(h,m,w,l);if l!=0{let pos=&*(l as *const WINDOWPOS);if pos.flags&SWP_NOSIZE==0||pos.flags&SWP_FRAMECHANGED!=0{let _=paint(h);}}r},
 WM_NCHITTEST=>{let native=DefSubclassProc(h,m,w,l);if let Some((x,y,b,d))=coords(h,l){if x>=b.left&&x<b.right&&y>=b.top&&y<b.bottom{if hit(x,y,b,d).is_some(){return HTBORDER as isize;}return HTCAPTION as isize;}}native},
 WM_NCMOUSEMOVE=>{let v=coords(h,l).is_some_and(|(x,y,b,d)|hit(x,y,b,d).is_some());let entering=v&&!HOT.get();hover(h,v);if entering{let mut t=TRACKMOUSEEVENT{cbSize:size_of::<TRACKMOUSEEVENT>() as u32,dwFlags:TME_LEAVE|TME_NONCLIENT,hwndTrack:h,dwHoverTime:0};TrackMouseEvent(&mut t);}if v{0}else{DefSubclassProc(h,m,w,l)}},
 0x02A2|WM_MOUSEMOVE if DOWN.get().is_none()=>{hover(h,false);DefSubclassProc(h,m,w,l)},
 WM_NCLBUTTONDOWN=>{if let Some(i)=coords(h,l).and_then(|(x,y,b,d)|hit(x,y,b,d)){DOWN.set(Some(i));SetCapture(h);return 0;}DefSubclassProc(h,m,w,l)},
 WM_NCLBUTTONDBLCLK if w==HTCAPTION as usize=>{act(h,2);0},
 WM_LBUTTONUP if DOWN.get().is_some()=>{let mut p=POINT{x:l as i16 as i32,y:(l>>16) as i16 as i32};if ClientToScreen(h,&mut p)!=0{finish_click(h,p);}else{DOWN.set(None);if GetCapture()==h{ReleaseCapture();}}0},
 WM_NCLBUTTONUP if DOWN.get().is_some()=>{finish_click(h,POINT{x:l as i16 as i32,y:(l>>16) as i16 as i32});0},
 WM_CANCELMODE|WM_CAPTURECHANGED=>{DOWN.set(None);hover(h,false);DefSubclassProc(h,m,w,l)},
 WM_NCDESTROY=>{DOWN.set(None);HOT.set(false);ATTACHED.set(null_mut());PIXELS.with(|p|*p.borrow_mut()=None);RemoveWindowSubclass(h,Some(sub),ID);DefSubclassProc(h,m,w,l)},
 _=>DefSubclassProc(h,m,w,l)}}
/// Attaches only to a window created by this application; rollback is stock title on next launch.
pub unsafe fn attach(h:HWND)->bool{if !enabled()||h.is_null(){return false;}DPI.set(dpi(h));let policy=1u32; // DWMNCRP_DISABLED
 if DwmSetWindowAttribute(h,2,&policy as *const _ as _,4)<0{return false;}
 if SetWindowSubclass(h,Some(sub),ID,0)==0{let p=0u32;DwmSetWindowAttribute(h,2,&p as *const _ as _,4);return false;}
 ATTACHED.set(h);let old=GetWindowLongPtrW(h,GWL_STYLE);SetWindowLongPtrW(h,GWL_STYLE,old&!(WS_CAPTION as isize));SetWindowPos(h,null_mut(),0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE|SWP_FRAMECHANGED);RedrawWindow(h,null(),null_mut(),RDW_INVALIDATE|RDW_FRAME);true}
pub unsafe fn colors(h:HWND,bg:u32,fg:u32){COLORS.set(Some((bg,fg)));if ATTACHED.get()==h{RedrawWindow(h,null(),null_mut(),RDW_INVALIDATE|RDW_FRAME);}}
#[cfg(test)]mod tests{use super::*;#[test]fn traffic_colors(){let(w,h,p)=pixels(96,0,false);assert_eq!((w,h),(66,22));assert_eq!(p[11*66+11],0xffff5f57);assert_eq!(p[11*66+33],0xfffebc2e);assert_eq!(p[11*66+55],0xff28c840);}}
