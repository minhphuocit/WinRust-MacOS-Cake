//! Shared single-line UTF-16 input for Search and Run.
use std::ops::Range;
const LIMIT: usize = 4096;
const HISTORY: usize = 48;
fn high(c: u16) -> bool { (0xd800..=0xdbff).contains(&c) }
fn low(c: u16) -> bool { (0xdc00..=0xdfff).contains(&c) }
fn prev(t: &[u16], p: usize) -> usize {
    if p == 0 { 0 } else if p >= 2 && low(t[p-1]) && high(t[p-2]) { p-2 } else { p-1 }
}
fn next(t: &[u16], p: usize) -> usize {
    if p >= t.len() { t.len() } else if p+1 < t.len() && high(t[p]) && low(t[p+1]) { p+2 } else { p+1 }
}
fn space(c: u16) -> bool { char::from_u32(c as u32).is_some_and(char::is_whitespace) }
#[derive(Clone, Default)]
struct Snapshot { text: Vec<u16>, pos: usize, anchor: usize }
#[derive(Default)]
pub struct Editor {
    pub text: Vec<u16>, pub pos: usize, pub anchor: usize,
    undo: Vec<Snapshot>, pending: Option<u16>,
}
impl Editor {
    pub fn selection(&self) -> Range<usize> { self.pos.min(self.anchor)..self.pos.max(self.anchor) }
    pub fn reset(&mut self, text: &[u16]) {
        *self = Self::default();
        self.text = clean(text, LIMIT); self.pos = self.text.len(); self.anchor = self.pos;
    }
    fn save(&mut self) {
        if self.undo.len() >= HISTORY { self.undo.remove(0); }
        self.undo.push(Snapshot { text:self.text.clone(), pos:self.pos, anchor:self.anchor });
    }
    pub fn undo(&mut self) -> bool {
        self.pending = None;
        if let Some(s) = self.undo.pop() { self.text=s.text; self.pos=s.pos; self.anchor=s.anchor; true } else { false }
    }
    pub fn select_all(&mut self) { self.pending=None; self.anchor=0; self.pos=self.text.len(); }
    pub fn move_to(&mut self, p: usize, extend: bool) {
        self.pending=None;
        self.pos=p.min(self.text.len());
        if self.pos>0 && self.pos<self.text.len() && low(self.text[self.pos]) && high(self.text[self.pos-1]) { self.pos-=1; }
        if !extend { self.anchor=self.pos; }
    }
    fn word(&self, p: usize, right: bool) -> usize {
        let mut p=p;
        if right {
            while p<self.text.len() && !space(self.text[p]) { p=next(&self.text,p); }
            while p<self.text.len() && space(self.text[p]) { p=next(&self.text,p); }
        } else {
            while p>0 && space(self.text[prev(&self.text,p)]) { p=prev(&self.text,p); }
            while p>0 && !space(self.text[prev(&self.text,p)]) { p=prev(&self.text,p); }
        }
        p
    }
    pub fn step(&mut self, right: bool, extend: bool, ctrl: bool) {
        let r=self.selection();
        let p=if !extend && !r.is_empty() && !ctrl { if right {r.end} else {r.start} }
            else if ctrl {self.word(self.pos,right)}
            else if right {next(&self.text,self.pos)} else {prev(&self.text,self.pos)};
        self.move_to(p,extend);
    }
    pub fn insert(&mut self, data: &[u16]) -> bool {
        self.pending=None;
        let r=self.selection();
        let data=clean(data,LIMIT-(self.text.len()-r.len()));
        if data.is_empty() { return false; }
        self.save(); let p=r.start+data.len(); self.text.splice(r,data); self.pos=p; self.anchor=p; true
    }
    pub fn input(&mut self,c:u16) -> bool {
        if high(c) { self.pending=Some(c); return false; }
        let pending=self.pending.take();
        if low(c) { if let Some(h)=pending { self.insert(&[h,c]) } else {false} }
        else if c>=0x20 && c!=0x7f { self.insert(&[c]) } else {false}
    }
    pub fn remove(&mut self,right:bool,ctrl:bool) -> bool {
        self.pending=None;
        let mut r=self.selection();
        if r.is_empty() {
            let p=if ctrl { self.word(self.pos,right) } else if right { next(&self.text,self.pos) } else {prev(&self.text,self.pos)};
            r=p.min(self.pos)..p.max(self.pos);
        }
        if r.is_empty() {return false;}
        self.save(); self.pos=r.start; self.anchor=self.pos; self.text.drain(r); true
    }
}
fn clean(data:&[u16], cap:usize)->Vec<u16> {
    let mut out=Vec::new();
    for c in char::decode_utf16(data.iter().copied()) {
        let c=c.unwrap_or(char::REPLACEMENT_CHARACTER);
        if c=='\0' {break;}
        let c=if c=='\r'||c=='\n'||c=='\t' {' '} else if c.is_control() {continue;} else {c};
        if out.len()+c.len_utf16()>cap {break;}
        out.extend_from_slice(c.encode_utf16(&mut [0;2]));
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    fn w(s:&str)->Vec<u16>{s.encode_utf16().collect()}
    #[test] fn edit_selection_and_undo(){let mut e=Editor::default(); e.reset(&w("abc"));e.step(false,true,false);assert_eq!(&e.text[e.selection()],&w("c"));e.insert(&w("XYZ"));assert_eq!(e.text,w("abXYZ"));assert!(e.undo());assert_eq!(e.text,w("abc"));assert_eq!(e.selection(),2..3);e.select_all();assert!(e.remove(false,false));assert!(e.text.is_empty());assert!(e.undo());assert_eq!(e.text,w("abc"));}
    #[test] fn unicode_and_movement(){let mut e=Editor::default(); e.reset(&w("a😀b"));e.step(false,false,false);assert_eq!(e.pos,3);e.step(false,false,false);assert_eq!(e.pos,1);e.remove(true,false);assert_eq!(e.text,w("ab"));e.input(0xd83d);e.input(0xde00);assert_eq!(e.text,w("a😀b"));}
    #[test] fn clipboard_normalize_and_limit(){let mut e=Editor::default();e.insert(&w("a\nb\tc"));assert_eq!(e.text,w("a b c"));e.select_all();e.insert(&w(&"😀".repeat(3000)));assert_eq!(e.text.len(),LIMIT);assert!(String::from_utf16(&e.text).is_ok());}
    #[test] fn word_and_delete(){let mut e=Editor::default();e.reset(&w("one two"));e.step(false,false,true);assert_eq!(e.pos,4);e.remove(true,true);assert_eq!(e.text,w("one "));e.move_to(0,false);e.remove(true,false);assert_eq!(e.text,w("ne "));}
}
