//! Types and the typed tree that the checker hands to the code generator.
use crate::{ast::Op, diag::Span};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum IK { I8, I16, I32, I64, U8, U16, U32, U64 }
impl IK {
    pub const ALL: [(IK, &'static str); 8] = [(IK::I8, "i8"), (IK::I16, "i16"), (IK::I32, "i32"), (IK::I64, "i64"), (IK::U8, "u8"), (IK::U16, "u16"), (IK::U32, "u32"), (IK::U64, "u64")];
    pub fn name(self) -> &'static str { Self::ALL.iter().find(|x| x.0 == self).unwrap().1 }
    pub fn range(self) -> (i128, i128) {
        match self { IK::I8 => (-128, 127), IK::I16 => (-32768, 32767), IK::I32 => (i32::MIN as _, i32::MAX as _), IK::I64 => (i64::MIN as _, i64::MAX as _), IK::U8 => (0, 255), IK::U16 => (0, 65535), IK::U32 => (0, u32::MAX as _), IK::U64 => (0, u64::MAX as _) }
    }
    pub fn wide(self, bits: i64) -> i128 { if self == IK::U64 { bits as u64 as i128 } else { bits as i128 } }
    pub fn fits(self, v: i128) -> bool { let (a, b) = self.range(); a <= v && v <= b }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Ty { Unit, Never, Bool, Int(IK), F64, Str, List(Box<Ty>), Map(Box<Ty>, Box<Ty>), Adt(u32, Vec<Ty>), Fn(Vec<Ty>, Box<Ty>), Param(u32), Var(u32), Err }
pub const I64: Ty = Ty::Int(IK::I64);
pub const OPTION: u32 = 0;
pub const RESULT: u32 = 1;
pub const ERROR: u32 = 2;
impl Ty {
    pub fn map(&self, f: &mut dyn FnMut(&Ty) -> Option<Ty>) -> Ty {
        if let Some(t) = f(self) { return t }
        match self {
            Ty::List(a) => Ty::List(Box::new(a.map(f))),
            Ty::Map(a, b) => Ty::Map(Box::new(a.map(f)), Box::new(b.map(f))),
            Ty::Adt(i, v) => Ty::Adt(*i, v.iter().map(|x| x.map(f)).collect()),
            Ty::Fn(a, r) => Ty::Fn(a.iter().map(|x| x.map(f)).collect(), Box::new(r.map(f))),
            t => t.clone(),
        }
    }
    pub fn subst(&self, a: &[Ty]) -> Ty { if a.is_empty() { self.clone() } else { self.map(&mut |t| if let Ty::Param(i) = t { a.get(*i as usize).cloned() } else { None }) } }
    /// Lives on the heap (may be a pointer).
    pub fn is_ref(&self) -> bool { matches!(self, Ty::Str | Ty::List(_) | Ty::Map(..) | Ty::Adt(..) | Ty::Fn(..)) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdtD { pub name: String, pub tps: Vec<String>, pub is_struct: bool, pub vars: Vec<(String, Vec<(String, Ty)>)> }

#[derive(Clone, Debug)]
pub struct TE { pub k: TK, pub ty: Ty, pub sp: Span }
#[derive(Clone, Debug)]
pub struct Place { pub local: usize, pub steps: Vec<Step>, pub ty: Ty }
#[derive(Clone, Debug)]
pub enum Step { Field(usize), Idx(TE), Key(TE) }
#[derive(Clone, Debug)]
pub enum TArg { Val(TE), Mut(Place) }
#[derive(Clone, Debug)]
pub enum TK {
    Unit, Int(i64), Float(f64), Bool(bool), Str(String), Concat(Vec<TE>), Local(usize),
    List(Vec<TE>), Map(Vec<(TE, TE)>), New(u32, usize, Vec<TE>), FnRef(u32, Vec<Ty>),
    Call(u32, Vec<Ty>, Vec<TArg>), CallV(Box<TE>, Vec<TE>), Op(u32, Vec<TE>),
    Field(Box<TE>, usize), Index(Box<TE>, Box<TE>), Neg(Box<TE>), Not(Box<TE>), Bin(Op, Box<TE>, Box<TE>), Conv(Box<TE>),
    If(Box<TE>, Box<TE>, Option<Box<TE>>), Match(Box<TE>, Vec<TArm>), Block(Vec<TS>, Option<Box<TE>>), Discard(Box<TE>),
    Lambda(Box<Lam>), Return(Option<Box<TE>>), Break, Continue, Provide(Vec<(u32, Option<TE>)>, Box<TE>),
}
#[derive(Clone, Debug)]
pub struct Lam { pub ps: Vec<usize>, pub caps: Vec<(usize, usize)>, pub locals: Vec<Ty>, pub body: TE }
#[derive(Clone, Debug)]
pub struct TArm { pub pats: Vec<TPat>, pub guard: Option<TE>, pub body: TE }
#[derive(Clone, Debug)]
pub enum TPat { Any, Bind(usize), Int(i64), Bool(bool), Str(String), Var(u32, usize, Vec<TPat>) }
#[derive(Clone, Debug)]
pub enum TS {
    Let(usize, TE), Set(Place, Option<Op>, TE, Span), Expr(TE), While(TE, TE),
    Range { var: usize, lo: TE, hi: TE, inc: bool, body: TE }, Each { var: usize, list: TE, body: TE }, Assert(TE, String),
}
#[derive(Clone, Debug)]
pub struct Sig { pub name: String, pub tps: Vec<Option<String>>, pub ps: Vec<(String, Ty, bool)>, pub ret: Ty, pub needs: Vec<u32>, pub ext: bool, pub sp: Span }
#[derive(Clone, Debug)]
pub struct TFn { pub sig: Sig, pub locals: Vec<Ty>, pub body: Option<TE> }
#[derive(Clone, Debug)]
pub struct SvcD { pub name: String, pub builtin: bool, pub ops: Vec<u32> }
#[derive(Clone, Debug)]
pub struct TestD { pub name: String, pub f: u32, pub ranges: Vec<Option<(i128, i128)>>, pub real: bool, pub sp: Span }
#[derive(Default, Debug)]
pub struct Prog { pub adts: Vec<AdtD>, pub fns: Vec<TFn>, pub svcs: Vec<SvcD>, pub ops: Vec<Sig>, pub tests: Vec<TestD>, pub main: Option<u32> }
