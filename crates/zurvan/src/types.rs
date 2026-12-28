//! Types and the typed tree that the checker hands to the code generator.
use crate::{ast::Op, diag::Span};
use serde::{Deserialize, Serialize};

pub use zurvan_core::IK;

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
    /// How a list keeps values of this type.
    pub fn elem(&self) -> u8 { match self { Ty::Bool => zurvan_core::ek::U8, Ty::Int(k) => k.elem(), _ => 0 } }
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
pub enum Step { Field(usize), Idx(TE, Ty), Key(TE) }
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
pub enum TPat { Any, Bind(usize), Int(i64), Range(i128, i128), Bool(bool), Str(String), Var(u32, usize, Vec<TPat>) }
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
