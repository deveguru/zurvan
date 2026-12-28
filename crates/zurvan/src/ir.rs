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
pub enum BO { And, Or, Xor, Add, Sub, Mul, Shl, Shr }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum I {
    Const(V, i64), Str(V, u32), Mov(V, V), Dup(V), Drop(V),
    Arith(Op, NK, V, V, V, Site), Cmp(Op, NK, V, V, V), Neg(NK, V, V, Site), Not(V, V), Conv(NK, NK, V, V, Site),
    Call(V, u32, Vec<V>), CallV(V, V, Vec<V>), Rt(V, u16, Vec<V>, Site),
    /// New(dst, variant or closure function, which fields are heap values, fields)
    New(V, u32, u64, Vec<V>), Get(V, V, u32), Put(V, u32, V), Tag(V, V), Uniq(V),
    /// The last number of `At`, `AtPut` and `Push` is how the list keeps its elements. `Push` takes the value over; the list has one owner.
    Len(V, V), At(V, V, V, Site, u8), AtPut(V, V, V, u8), Push(V, V, u8),
    /// Bits and arithmetic that wraps around: an ordinary machine instruction each.
    Bits(BO, IK, V, V, V),
    /// Square root, rounding down, rounding up.
    Float(FO, V, V),
    /// Goes to the block that belongs to the value, else to the last one: (value, first case, cases, else).
    Switch(V, i64, Vec<u32>, u32),
    Out(u32, V), In(V, u32),
    /// At the end of every loop: stops here when the task was cancelled.
    Poll,
    Jmp(u32), Br(V, u32, u32), Ret(V),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IFn { pub name: String, pub params: u32, pub regs: u32, pub blocks: Vec<Vec<I>>, pub closure: bool }
pub use zurvan_core::RT;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ITest { pub name: String, pub f: u32, pub params: Vec<(u32, Option<(i128, i128)>)>, pub real: bool, pub at: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IProg { pub fns: Vec<IFn>, pub strs: Vec<String>, pub types: Vec<RT>, pub sites: Vec<String>, pub ops: Vec<String>, pub tests: Vec<ITest>, pub main: Option<u32>, pub error_ty: u32 }
