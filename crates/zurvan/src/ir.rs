//! The small register code that both engines run. Every value is one 64-bit slot.
//! Heap values are counted; `Dup` and `Drop` are written by the compiler, so memory is freed at once and never by hand.
use crate::{ast::Op, types::IK};
use serde::{Deserialize, Serialize};
pub type V = u32;
pub type Site = u32;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum NK { I(IK), F }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FO { Sqrt, Floor, Ceil }
/// `Shl` and `Shr` count modulo the size of the number.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BO { And, Or, Xor, Add, Sub, Mul, Shl, Shr, /* one more, in a loop that has just looked at its end */ Step }
/// Steps of `Pack`: `A` is a value from outside the loop (by its place in `args`), `T` the result of an earlier step.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PV { A(u8), T(u8) }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PS { /** list, first place (none: the counter itself) */ Load(u8, Option<u8>), Store(u8, Option<u8>, PV), Op(Op, PV, PV), Sqrt(PV) }
/// `inside`: places that must fit in a length; `apart`: lists that must not be the same one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pack { pub d: V, pub from: V, pub to: V, pub args: Vec<V>, pub inside: Vec<(Option<u8>, u8)>, pub apart: Vec<(u8, u8)>, pub steps: Vec<PS> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum I {
    Const(V, i64), Str(V, u32), Mov(V, V),
    /// The last word of `Dup`, `Drop` and `Uniq`: surely an object, never a small variant.
    Dup(V, bool), Drop(V, bool),
    Arith(Op, NK, V, V, V, Site), Cmp(Op, NK, V, V, V), Neg(NK, V, V, Site), Not(V, V), Conv(NK, NK, V, V, Site),
    Call(V, u32, Vec<V>), CallV(V, V, Vec<V>), Rt(V, u16, Vec<V>, Site),
    /// New(dst, variant or closure function, which fields are heap values, fields)
    New(V, u32, u64, Vec<V>), Get(V, V, u32), Put(V, u32, V), Tag(V, V), Uniq(V, V, bool),
    /// The last number of `At`, `AtPut` and `Push` is how the list keeps its elements. `Push` takes the value over; the list has one owner.
    Len(V, V), At(V, V, V, Site, u8), AtPut(V, V, V, u8), Push(V, V, u8),
    /// The pieces of `At` and `AtPut`, made by the optimizer: where the elements are, stop when outside, read, write.
    Ptr(V, V), Chk(V, V, Site), Ld(V, V, V, u8), St(V, V, V, u8),
    /// `Uniq` for the element at a place of a list (value, list, place), which gets the new object when there is one.
    Own(V, V, V, V, bool),
    /// How many elements fit before a list moves, and writing down how many it has.
    Cap(V, V), SetLen(V, V),
    /// Bits and arithmetic that wraps around: an ordinary machine instruction each.
    Bits(BO, IK, V, V, V),
    /// Square root, rounding down, rounding up.
    Float(FO, V, V),
    /// Goes to the block that belongs to the value, else to the last one: (value, first case, cases, else).
    Switch(V, i64, Vec<u32>, u32),
    /// Several turns of a simple loop at once; gives the counter from which the ordinary loop goes on. Doing nothing is a right answer too.
    Pack(Box<Pack>),
    /// Two decimal numbers in one register, only for the code generator (`pairs.rs`): fields next to each other, arithmetic,
    /// the same number twice, the sum of both, one of them alone (the upper one?), a pair of two single
    /// numbers, and both square roots.
    Get2(V, V, u32), Put2(V, u32, V), Arith2(Op, V, V, V), Both(V, V), Sum2(V, V), Half(V, V, bool), Join(V, V, V), Sqrt2(V, V), /** fields of two objects, and the sums of two pairs */ Load2(V, V, u32, V, u32), Sums(V, V, V), /** the upper number of a pair twice */ Upper2(V, V),
    Out(u32, V), In(V, u32),
    /// At the end of every loop: stops here when the task was cancelled.
    Poll,
    Jmp(u32), Br(V, u32, u32), Ret(V),
}
/// `moved`: a bit for every parameter that the function owns (`mut`); the others are only lent to it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IFn { pub name: String, pub params: u32, pub regs: u32, pub blocks: Vec<Vec<I>>, pub closure: bool, pub moved: u64 }
pub use zurvan_core::RT;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ITest { pub name: String, pub f: u32, pub params: Vec<(u32, Option<(i128, i128)>)>, pub real: bool, pub at: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IProg { pub fns: Vec<IFn>, pub strs: Vec<String>, pub types: Vec<RT>, pub sites: Vec<String>, pub ops: Vec<String>, pub tests: Vec<ITest>, pub main: Option<u32>, pub error_ty: u32, /** types that never come out of JSON */ #[serde(default)] pub closed: Vec<String>, /** what packages may touch only in part: service, hosts or folders */ #[serde(default)] pub limits: Vec<(String, Vec<String>)> }

/// Which registers an instruction reads and which one it writes, once for looking and once for changing.
macro_rules! operands { ($me:expr, $u:ident, $d:ident) => { match $me {
    I::Const(d, _) | I::Str(d, _) | I::In(d, _) => $d(d),
    I::Mov(d, a) | I::Neg(_, d, a, _) | I::Not(d, a) | I::Conv(_, _, d, a, _) | I::Get(d, a, _) | I::Tag(d, a) | I::Uniq(d, a, _) | I::Len(d, a) | I::Ptr(d, a) | I::Cap(d, a) | I::Get2(d, a, _) | I::Both(d, a) | I::Sum2(d, a) | I::Half(d, a, _) | I::Sqrt2(d, a) | I::Upper2(d, a) | I::Float(_, d, a) => { $u(a); $d(d) }
    I::Dup(a, _) | I::Drop(a, _) | I::Out(_, a) | I::Br(a, _, _) | I::Ret(a) | I::Switch(a, ..) => $u(a),
    I::Arith(_, _, d, a, b, _) | I::Cmp(_, _, d, a, b) | I::At(d, a, b, _, _) | I::Ld(d, a, b, _) | I::Bits(_, _, d, a, b) | I::Arith2(_, d, a, b) | I::Join(d, a, b) | I::Load2(d, a, _, b, _) | I::Sums(d, a, b) => { $u(a); $u(b); $d(d) }
    I::Call(d, _, v) | I::Rt(d, _, v, _) | I::New(d, _, _, v) => { for a in v { $u(a) } $d(d) }
    I::CallV(d, f, v) => { $u(f); for a in v { $u(a) } $d(d) }
    I::SetLen(a, b) | I::Put(a, _, b) | I::Put2(a, _, b) | I::Push(a, b, _) | I::Chk(a, b, _) => { $u(a); $u(b) }
    I::Own(d, a, b, c, _) => { $u(a); $u(b); $u(c); $d(d) }
    I::AtPut(a, b, c, _) | I::St(a, b, c, _) => { $u(a); $u(b); $u(c) }
    I::Poll | I::Jmp(_) => {}
    I::Pack(p) => { let Pack { d, from, to, args, .. } = p.at(); $u(from); $u(to); for a in args { $u(a) } $d(d) }
} } }
/// Looks through the box with the same words for reading and for changing.
trait At { type T; fn at(self) -> Self::T; }
impl<'a> At for &'a Box<Pack> { type T = &'a Pack; fn at(self) -> &'a Pack { self } }
impl<'a> At for &'a mut Box<Pack> { type T = &'a mut Pack; fn at(self) -> &'a mut Pack { self } }
impl I {
    pub fn look(&self, mut u: impl FnMut(V), mut d: impl FnMut(V)) { let mut u = |x: &V| u(*x); let mut d = |x: &V| d(*x); operands!(self, u, d) }
    pub fn change(&mut self, mut u: impl FnMut(&mut V), mut d: impl FnMut(&mut V)) { operands!(self, u, d) }
    pub fn def(&self) -> Option<V> { let mut r = None; self.look(|_| {}, |d| r = Some(d)); r }
    pub fn uses(&self, f: impl FnMut(V)) { self.look(f, |_| {}) }
    /// Where a last instruction goes.
    pub fn next(&self) -> Vec<u32> { match self { I::Jmp(t) => vec![*t], I::Br(_, a, b) => if a == b { vec![*a] } else { vec![*a, *b] }, I::Switch(_, _, t, n) => { let mut v = t.clone(); v.push(*n); v.sort_unstable(); v.dedup(); v } _ => vec![] } }
    pub fn retarget(&mut self, mut f: impl FnMut(&mut u32)) { match self { I::Jmp(t) => f(t), I::Br(_, a, b) => { f(a); f(b) } I::Switch(_, _, t, n) => { t.iter_mut().for_each(&mut f); f(n) } _ => {} } }
    pub fn ends(&self) -> bool { matches!(self, I::Jmp(_) | I::Br(..) | I::Ret(_) | I::Switch(..)) }
}
