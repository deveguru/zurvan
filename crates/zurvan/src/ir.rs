//! The small register code that both engines run. Every value is one 64-bit slot.
//! Heap values are counted; `Dup` and `Drop` are written by the compiler, so memory is freed at once and never by hand.
use crate::{ast::Op, types::IK};
use serde::{Deserialize, Serialize};
pub type V = u32;
pub type Site = u32;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum NK { I(IK), F }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum I {
    Const(V, i64), Str(V, u32), Mov(V, V), Dup(V), Drop(V),
    Arith(Op, NK, V, V, V, Site), Cmp(Op, NK, V, V, V), Neg(NK, V, V, Site), Not(V, V), Conv(NK, NK, V, V, Site),
    Call(V, u32, Vec<V>), CallV(V, V, Vec<V>), Rt(V, u16, Vec<V>, Site),
    /// New(dst, variant or closure function, which fields are heap values, fields)
    New(V, u32, u64, Vec<V>), Get(V, V, u32), Put(V, u32, V), Tag(V, V), Uniq(V),
    Len(V, V), At(V, V, V, Site), AtPut(V, V, V),
    Out(u32, V), In(V, u32),
    /// At the end of every loop: stops here when the task was cancelled.
    Poll,
    Jmp(u32), Br(V, u32, u32), Ret(V),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IFn { pub name: String, pub params: u32, pub regs: u32, pub blocks: Vec<Vec<I>>, pub closure: bool }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RT { Unit, Bool, Int(IK), F64, Str, List(u32), Map(u32, u32), Adt { name: String, st: bool, vars: Vec<(String, Vec<(String, u32)>)> }, Fn }
impl RT { pub fn is_ref(&self) -> bool { matches!(self, RT::Str | RT::List(_) | RT::Map(..) | RT::Adt { .. } | RT::Fn) } }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ITest { pub name: String, pub f: u32, pub params: Vec<(u32, Option<(i128, i128)>)>, pub real: bool, pub at: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IProg { pub fns: Vec<IFn>, pub strs: Vec<String>, pub types: Vec<RT>, pub sites: Vec<String>, pub ops: Vec<String>, pub tests: Vec<ITest>, pub main: Option<u32>, pub error_ty: u32 }
