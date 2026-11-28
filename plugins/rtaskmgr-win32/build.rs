// Builds resources from the original manifest and ICO using MSYS2 windres.
// No C compiler/preprocessor or downloaded executables required: generate the
// standard numeric RT_ICON / RT_GROUP_ICON / RT_MANIFEST RES records in Rust.
use std::{env,fs,path::PathBuf,process::Command};
fn u16le(v:&mut Vec<u8>,n:u16){v.extend(n.to_le_bytes());}
fn u32le(v:&mut Vec<u8>,n:u32){v.extend(n.to_le_bytes());}
fn record(v:&mut Vec<u8>,ty:u16,id:u16,data:&[u8],lang:u16){
    u32le(v,data.len().try_into().expect("resource too large"));u32le(v,32);
    u16le(v,0xffff);u16le(v,ty);u16le(v,0xffff);u16le(v,id);
    u32le(v,0);u16le(v,0x1030);u16le(v,lang);u32le(v,0);u32le(v,0);
    v.extend(data);while v.len()%4!=0{v.push(0);}
}
fn main(){
    println!("cargo:rerun-if-changed=app.ico");println!("cargo:rerun-if-changed=app.manifest");println!("cargo:rerun-if-env-changed=WINRUST_WINDRES");
    assert_eq!(env::var("TARGET").unwrap(),"x86_64-pc-windows-gnu","Stage04 targets Windows GNU x64");
    let ico=fs::read("app.ico").expect("read app.ico");assert!(ico.len()>=6&&ico[..4]==[0,0,1,0]);
    let count=u16::from_le_bytes([ico[4],ico[5]]) as usize;assert!(count>0&&count<=256&&ico.len()>=6+16*count);
    let mut res=vec![];record(&mut res,0,0,&[],0); // mandatory dummy header (flags zeroed below)
    res[20..22].copy_from_slice(&[0,0]);
    let mut group=ico[..6].to_vec();
    for i in 0..count{let d=&ico[6+16*i..22+16*i];let len=u32::from_le_bytes(d[8..12].try_into().unwrap()) as usize;let off=u32::from_le_bytes(d[12..16].try_into().unwrap()) as usize;assert!(off>=6+16*count&&len>0&&off.checked_add(len).is_some_and(|n|n<=ico.len()));let id=(i+1) as u16;record(&mut res,3,id,&ico[off..off+len],0x409);group.extend(&d[..12]);u16le(&mut group,id);}
    record(&mut res,14,1,&group,0x409);record(&mut res,24,1,&fs::read("app.manifest").unwrap(),0x409);
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());let input=out.join("app.res");let obj=out.join("app-res.o");fs::write(&input,res).unwrap();
    let windres=env::var_os("WINRUST_WINDRES").unwrap_or_else(||"windres.exe".into());
    let status=Command::new(windres).args(["-J","res","-O","coff","-F","pe-x86-64","-i"]).arg(&input).arg("-o").arg(&obj).status().expect("windres.exe not found; set MSYS2 MINGW64 PATH");assert!(status.success(),"windres resource conversion failed");
    println!("cargo:rustc-link-arg={}",obj.display());
}
