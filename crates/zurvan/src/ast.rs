//! The syntax tree, exactly as written.
use crate::diag::Span;

#[derive(Clone, Debug)]
pub struct TyE { pub k: TyK, pub sp: Span }
#[derive(Clone, Debug)]
pub enum TyK { Name(String, Vec<TyE>), Opt(Box<TyE>), Fn(Vec<TyE>, Box<TyE>), Unit }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Op { Add, Sub, Mul, Div, Rem, Eq, Ne, Lt, Le, Gt, Ge, And, Or }

#[derive(Clone, Debug)]
pub struct Expr { pub k: EK, pub sp: Span }
#[derive(Clone, Debug)]
pub enum SPart { Lit(String), Ex(Expr) }
#[derive(Clone, Debug)]
pub struct Arg { pub name: Option<String>, pub mt: bool, pub e: Expr }
#[derive(Clone, Debug)]
pub enum EK {
    Int(u64), Float(f64), Bool(bool), Str(Vec<SPart>), Unit, Name(String), Dot(String),
    List(Vec<Expr>), Map(Vec<(Expr, Expr)>), Struct(String, Vec<(String, Expr)>, Option<Box<Expr>>),
    Call(Box<Expr>, Vec<Arg>), Method(Box<Expr>, String, Vec<Arg>), Field(Box<Expr>, String), Index(Box<Expr>, Box<Expr>),
    Neg(Box<Expr>), Not(Box<Expr>), Bin(Op, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>), Match(Box<Expr>, Vec<Arm>), Block(Block),
    Lambda(Vec<(String, Option<TyE>)>, Box<Expr>),
    Try(Box<Expr>), Or(Box<Expr>, Box<Expr>), Catch(Box<Expr>, String, Box<Expr>), Fail(Box<Expr>),
    Return(Option<Box<Expr>>), Break, Continue, Provide(String, Vec<(String, Expr)>, Block),
}
#[derive(Clone, Debug)]
pub struct Arm { pub pats: Vec<Pat>, pub guard: Option<Expr>, pub body: Expr }
#[derive(Clone, Debug)]
pub struct Pat { pub k: PK, pub sp: Span }
#[derive(Clone, Debug)]
pub enum PK { Any, Bind(String), Int(i128), Range(Option<i128>, Option<i128>), Bool(bool), Str(String), Var(Option<String>, String, Vec<Pat>) }
#[derive(Clone, Debug)]
pub struct Block { pub st: Vec<Stmt>, pub last: Option<Box<Expr>>, pub end: Span }
#[derive(Clone, Debug)]
pub struct Stmt { pub k: SK, pub sp: Span }
#[derive(Clone, Debug)]
pub enum SK {
    Let { name: String, mt: bool, ty: Option<TyE>, val: Expr },
    Set { place: Expr, op: Option<Op>, val: Expr },
    Expr(Expr), While(Expr, Block), WhileLet(Pat, Expr, Block), For(String, Expr, Option<(Expr, bool)>, Block), Assert(Expr),
}

#[derive(Clone, Debug)]
pub struct Param { pub name: String, pub mt: bool, pub ty: TyE, pub range: Option<(i128, i128)>, pub sp: Span }
#[derive(Clone, Debug)]
pub struct FnD {
    pub recv: Option<String>, pub name: String, pub sp: Span, pub tps: Vec<(String, Option<String>)>, pub ps: Vec<Param>, pub ret: Option<TyE>,
    /// None: cannot fail. Some(None): fails with the standard `Error`.
    pub fails: Option<Option<TyE>>, pub needs: Vec<(String, Span)>, pub body: Option<Block>, pub doc: String, pub tool: bool,
}
#[derive(Clone, Debug)]
pub enum Item {
    Fn(FnD),
    Struct { name: String, sp: Span, tps: Vec<String>, fields: Vec<(String, TyE)> },
    Enum { name: String, sp: Span, tps: Vec<String>, vars: Vec<(String, Vec<TyE>)> },
    Const { name: String, sp: Span, ty: Option<TyE>, val: Expr },
    Test(String, FnD),
    Service { name: String, sp: Span, ops: Vec<FnD> },
    Route { method: String, path: String, f: FnD },
    Agent { name: String, sp: Span, fields: Vec<(String, Expr)> },
}
