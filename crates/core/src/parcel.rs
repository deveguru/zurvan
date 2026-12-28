//! A value outside of any task: how data goes from one task to another.
use crate::{heap::*, map::*, obj::*};
use alloc::vec::Vec;

/// `Raw` is a number; `Nums` a list of numbers as it is in memory.
pub enum P { Raw(u64), Rec(u32, u64, Vec<P>), List(Vec<P>), Nums(u8, Vec<u8>), Str(u8, Vec<u8>), Map(bool, bool, Vec<(P, P)>) }
/// `low` says that the stack is nearly used up; then the rest is left out and the caller reports it.
pub fn pack(v: u64, low: &dyn Fn() -> bool) -> P {
    if !heap(v) || low() { return P::Raw(if heap(v) { 0 } else { v }) } let o = obj(v); let one = |x: u64, r: bool| if r { pack(x, low) } else { P::Raw(x) };
    match o.kind {
        REC => { let m = rec_mask(v); P::Rec(o.tag, m, fields(v).iter().enumerate().map(|(i, x)| one(*x, m >> i & 1 == 1)).collect()) }
        LIST => if o.flag != 0 { P::List(items(v).iter().map(|x| pack(*x, low)).collect()) } else { P::Nums(o.sub, raw(v).to_vec()) }
        STR => P::Str(o.sub, raw(v).to_vec()), _ => P::Map(o.sub != 0, o.flag != 0, pairs(v).map(|(k, x)| (one(k, o.sub != 0), one(x, o.flag != 0))).collect()),
    }
}
impl Heap {
    pub fn unpack(&mut self, p: &P) -> u64 {
        match p {
            P::Raw(v) => *v, P::Rec(t, m, f) => { let f: Vec<u64> = f.iter().map(|x| self.unpack(x)).collect(); self.rec(*t, *m, &f) } P::List(l) => { let v = self.list(ek::W8, true, l.len()); for x in l { let x = self.unpack(x); self.push(v, x) } v }
            P::Nums(e, b) => self.list_raw(*e, false, b), P::Str(a, s) => { let v = self.bytes(s); obj(v).sub = *a; v }
            P::Map(s, r, l) => { let v = self.map(*s, *r, l.len()); for (k, x) in l { let (k, x) = (self.unpack(k), self.unpack(x)); self.map_put(v, k, x); if *s { self.release(k) } } v }
        }
    }
}
