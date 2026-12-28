//! The fast engine: register code to machine code (Cranelift).
use crate::{ast::Op, ir::*, lower::INSIDE, rt::{self, *}, vm};
use zurvan_core::{O_CAP, O_FIELDS, O_LEN, O_PTR, O_TAG, class, ek, rec_head, rec_size, width};
use cranelift_codegen::{ir::{self, AbiParam, InstBuilder, MemFlagsData as MF, StackSlotData, StackSlotKind, condcodes::*, types::*, Value}, settings::{self, Configurable}};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Switch, Variable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};

/// Every shortcut can be switched off by name, `ZURVAN_WITHOUT=alloc,push`, so that a wrong answer shows which one is to blame.
pub const SHORTCUTS: &[&str] = &["alloc", "push", "uniq", "switch"];
pub fn without(n: &str) -> bool { static W: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| std::env::var("ZURVAN_WITHOUT").unwrap_or_default().split(',').map(String::from).collect()); W.iter().any(|x| x == n || x == "all") }
pub struct Jit { pub table: Vec<*const u8>, _m: JITModule }
extern "C" fn h_rt(c: *mut Ctx, f: u64, a: *const u64, n: u64, s: u64) -> u64 { let c = unsafe { &mut *c }; c.site = s as u32; let a = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(a, n as usize) } }; let r = rt::TABLE[f as usize].1(c, a); c.after(); r }
extern "C" fn h_new(c: *mut Ctx, tag: u64, mask: u64, a: *const u64, n: u64) -> u64 { let a = if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(a, n as usize) } }; unsafe { &mut *c }.rec(tag as u32, mask, a) }
/// Its last owner is gone.
extern "C" fn h_end(c: *mut Ctx, v: u64) { unsafe { &mut *c }.h.end(v) }
extern "C" fn h_uniq(c: *mut Ctx, v: u64) -> u64 { unsafe { &mut *c }.h.uniq(v) }
extern "C" fn h_push(c: *mut Ctx, l: u64, v: u64) { unsafe { &mut *c }.h.push(l, v) }
/// why: 0 range of a list, 1 arithmetic, 2 conversion, 3 stack used up, 4 cancelled
extern "C" fn h_trap(c: *mut Ctx, why: u64, x: u64, y: u64, k: u64, s: u64) {
    let c = unsafe { &mut *c }; if why < 3 { c.site = s as u32 } let nk = |k: u64| if k == 8 { NK::F } else { NK::I(IK::ALL[k as usize].0) };
    match why { 0 => { vm::out_of_range(c, x, y as usize); } 1 => { let ops = [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem]; let m = vm::arith(ops[(k >> 8) as usize], nk(k & 255), x, y).err().unwrap_or("arithmetic error".into()); c.fail(m); } 2 => { let m = vm::conv(nk(k >> 8), nk(k & 255), x).err().unwrap_or("conversion error".into()); c.fail(m); } 3 => { c.fail(TOO_DEEP); } _ => { c.fail("cancelled"); } }
}
fn kn(k: NK) -> i64 { match k { NK::F => 8, NK::I(k) => IK::ALL.iter().position(|x| x.0 == k).unwrap() as i64 } }

pub fn compile(p: &IProg, strs: &[u64]) -> Result<Jit, String> {
    let mut fl = settings::builder(); for (k, v) in [("opt_level", "speed"), ("is_pic", "false"), ("enable_verifier", if cfg!(debug_assertions) { "true" } else { "false" })] { fl.set(k, v).map_err(|e| e.to_string())? }
    let isa = cranelift_native::builder().map_err(|e| e.to_string())?.finish(settings::Flags::new(fl)).map_err(|e| e.to_string())?;
    let mut jb = JITBuilder::with_isa(isa, default_libcall_names());
    for (n, a) in [("h_rt", h_rt as *const u8), ("h_new", h_new as *const u8), ("h_end", h_end as *const u8), ("h_uniq", h_uniq as *const u8), ("h_trap", h_trap as *const u8), ("h_push", h_push as *const u8)] { jb.symbol(n, a); }
    // very old processors have no instruction for these
    extern "C" fn floor(x: f64) -> f64 { x.floor() } extern "C" fn ceil(x: f64) -> f64 { x.ceil() } jb.symbol("floor", floor as *const u8); jb.symbol("ceil", ceil as *const u8);
    let mut m = JITModule::new(jb); let sig = |m: &JITModule, n: usize, r: bool| { let mut s = m.make_signature(); s.params = vec![AbiParam::new(I64); n]; if r { s.returns.push(AbiParam::new(I64)) } s };
    let mut h = vec![]; for (n, a, r) in [("h_rt", 5, true), ("h_new", 5, true), ("h_end", 2, false), ("h_uniq", 2, true), ("h_trap", 6, false), ("h_push", 3, false)] { let s = sig(&m, a, r); h.push(m.declare_function(n, Linkage::Import, &s).map_err(|e| e.to_string())?) }
    let mut ids: Vec<FuncId> = vec![]; for (i, f) in p.fns.iter().enumerate() { let s = sig(&m, f.params as usize + 1, true); ids.push(m.declare_function(&format!("f{i}"), Linkage::Local, &s).map_err(|e| e.to_string())?) }
    let mut fc = FunctionBuilderContext::new(); let mut cx = m.make_context();
    for (i, f) in p.fns.iter().enumerate() { cx.func.signature = sig(&m, f.params as usize + 1, true); build(&mut m, &mut cx.func, &mut fc, f, &ids, &h, strs); m.define_function(ids[i], &mut cx).map_err(|e| format!("{}: {e:?}", f.name))?; m.clear_context(&mut cx) }
    m.finalize_definitions().map_err(|e| e.to_string())?;
    Ok(Jit { table: ids.iter().map(|i| m.get_finalized_function(*i)).collect(), _m: m })
}
pub fn call(c: &mut Ctx, f: u32, a: &[u64]) -> u64 {
    let p = unsafe { *c.table.add(f as usize) }; let c: *mut Ctx = c;
    macro_rules! go { ($($i:literal)*) => { unsafe { std::mem::transmute::<*const u8, extern "C" fn(*mut Ctx $(, go!(@ $i))*) -> u64>(p)(c $(, a[$i])*) } }; (@ $i:literal) => { u64 } }
    match a.len() { 0 => go!(), 1 => go!(0), 2 => go!(0 1), 3 => go!(0 1 2), 4 => go!(0 1 2 3), 5 => go!(0 1 2 3 4), 6 => go!(0 1 2 3 4 5), 7 => go!(0 1 2 3 4 5 6), 8 => go!(0 1 2 3 4 5 6 7), n => unsafe { (*c).fail(format!("{n} parameters are too many here")) } }
}

fn build(m: &mut JITModule, func: &mut ir::Function, fc: &mut FunctionBuilderContext, f: &IFn, ids: &[FuncId], h: &[FuncId], strs: &[u64]) {
    let mut b = FunctionBuilder::new(func, fc); let entry = b.create_block(); b.append_block_params_for_function_params(entry); b.switch_to_block(entry);
    let ps = b.block_params(entry).to_vec(); let ctx = ps[0]; let vars: Vec<Variable> = (0..f.regs).map(|_| b.declare_var(I64)).collect(); let zero = b.ins().iconst(I64, 0);
    for (i, v) in vars.iter().enumerate() { let x = if i < f.params as usize { ps[i + 1] } else { zero }; b.def_var(*v, x) }
    let blocks: Vec<ir::Block> = f.blocks.iter().map(|_| b.create_block()).collect(); let out = b.create_block(); let hr: Vec<_> = h.iter().map(|x| m.declare_func_in_func(*x, b.func)).collect();
    // one shared buffer for the arguments of built-in functions
    let most = f.blocks.iter().flatten().map(|i| match i { I::Rt(_, _, a, _) | I::New(_, _, _, a) => a.len(), I::Arith(Op::Rem, NK::F, ..) => 2, _ => 0 }).max().unwrap_or(0); let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8 * most.max(1) as u32, 3));
    // a function that calls nothing cannot go deep
    let leaf = !f.blocks.iter().flatten().any(|i| matches!(i, I::Call(..) | I::CallV(..)));
    // three kinds of memory that never overlap: the task, the heads of objects, and what is inside them. Writing one keeps
    // what was read from the others, so a loop over a list does not read its address and length again and again.
    let mut region = |n: u32| { let r = b.func.dfg.alias_regions.insert(ir::AliasRegionData { user_id: n, description: "".into() }); MF::trusted().with_alias_region(Some(r)) }; let (mt, mf, mi) = (region(1), region(2), region(3));
    if leaf { b.ins().jump(blocks[0], &[]); } else { let lim = b.ins().load(I64, mt, ctx, C_LIMIT); let sp = b.ins().get_stack_pointer(I64); let (deep, go) = (b.create_block(), b.create_block()); b.set_cold_block(deep); let c = b.ins().icmp(IntCC::UnsignedLessThan, sp, lim); b.ins().brif(c, deep, &[], go, &[]);
    b.switch_to_block(deep); let w = b.ins().iconst(I64, 3); b.ins().call(hr[4], &[ctx, w, zero, zero, zero, zero]); b.ins().jump(out, &[]); b.switch_to_block(go); b.ins().jump(blocks[0], &[]); }
    let slow = [without("alloc"), without("push"), without("uniq")];
    for (bi, code) in f.blocks.iter().enumerate() {
        b.switch_to_block(blocks[bi]);
        for i in code {
            macro_rules! g { ($x:expr) => { b.use_var(vars[*$x as usize]) } }
            macro_rules! s { ($d:expr, $v:expr) => { { let v = $v; b.def_var(vars[*$d as usize], v) } } }
            macro_rules! k { ($v:expr) => { b.ins().iconst(I64, $v as i64) } }
            // stops the function when `$c` holds
            macro_rules! trap { ($c:expr, $why:expr, $x:expr, $y:expr, $k:expr, $s:expr) => { { let (t, n) = (b.create_block(), b.create_block()); b.set_cold_block(t); b.ins().brif($c, t, &[], n, &[]); b.switch_to_block(t); let (w, kk, st) = (k!($why), k!($k), k!(*$s)); b.ins().call(hr[4], &[ctx, w, $x, $y, kk, st]); b.ins().jump(out, &[]); b.switch_to_block(n); } } }
            macro_rules! check { () => { { let t = b.ins().load(I64, mt, ctx, C_TRAP); let n = b.create_block(); b.ins().brif(t, out, &[], n, &[]); b.switch_to_block(n); } } }
            macro_rules! args { ($a:expr) => { { for (i, x) in $a.iter().enumerate() { let v = g!(x); b.ins().stack_store(I64, v, slot, 8 * i as i32); } b.ins().stack_addr(I64, slot, 0) } } }
            let fl = |b: &mut FunctionBuilder, v: Value| b.ins().bitcast(F64, MF::new(), v); let un = |b: &mut FunctionBuilder, v: Value| b.ins().bitcast(I64, MF::new(), v);
            match i {
                I::Const(d, v) => s!(d, k!(*v)), I::Mov(d, x) => s!(d, g!(x)),
                I::Str(d, x) => s!(d, k!(strs[*x as usize])),
                I::Dup(x) | I::Drop(x) => {
                    // pointers are even and not zero; small variants are odd; a count below zero is never touched
                    let v = g!(x); let (y, n) = (b.create_block(), b.create_block()); let c = small_value(&mut b, v); b.ins().brif(c, n, &[], y, &[]); b.switch_to_block(y); let r = b.ins().load(I32, mf, v, 0); let q = b.create_block();
                    if matches!(i, I::Drop(_)) { let (l, k) = (b.create_block(), b.create_block()); let c = b.ins().icmp_imm_s(IntCC::Equal, r, 1); b.ins().brif(c, l, &[], k, &[]); b.switch_to_block(l); b.ins().call(hr[2], &[ctx, v]); b.ins().jump(n, &[]); b.switch_to_block(k) }
                    let c = b.ins().icmp_imm_s(IntCC::SignedGreaterThan, r, 0); b.ins().brif(c, q, &[], n, &[]); b.switch_to_block(q); let r = b.ins().iadd_imm_s(r, if matches!(i, I::Dup(_)) { 1 } else { -1 }); b.ins().store(mf, r, v, 0); b.ins().jump(n, &[]); b.switch_to_block(n)
                }
                I::Arith(op, NK::F, d, x, y, _) => { let (x, y) = (g!(x), g!(y)); if *op == Op::Rem { b.ins().stack_store(I64, x, slot, 0); b.ins().stack_store(I64, y, slot, 8); } let (p, q) = (fl(&mut b, x), fl(&mut b, y)); let r = match op { Op::Add => b.ins().fadd(p, q), Op::Sub => b.ins().fsub(p, q), Op::Mul => b.ins().fmul(p, q), Op::Div => b.ins().fdiv(p, q), _ => { let a = b.ins().stack_addr(I64, slot, 0); let (fi, two, z) = (k!(rt::id("%frem")), k!(2), k!(0)); let c = b.ins().call(hr[0], &[ctx, fi, a, two, z]); let v = b.inst_results(c)[0]; fl(&mut b, v) } }; s!(d, un(&mut b, r)) }
                I::Arith(op, NK::I(k), d, x, y, st) => {
                    let (x, y) = (g!(x), g!(y)); let code = (*op as i64) << 8 | kn(NK::I(*k)); let (lo, hi) = k.range();
                    let small = |b: &mut FunctionBuilder, r: Value| { let a = b.ins().icmp_imm_s(IntCC::SignedLessThan, r, lo as i64); let c = b.ins().icmp_imm_s(IntCC::SignedGreaterThan, r, hi as i64); b.ins().bor(a, c) };
                    if matches!(op, Op::Div | Op::Rem) {
                        let z = b.ins().icmp_imm_s(IntCC::Equal, y, 0); trap!(z, 1, x, y, code, st);
                        if *k == IK::U64 { let r = if *op == Op::Div { b.ins().udiv(x, y) } else { b.ins().urem(x, y) }; s!(d, r) }
                        else if *op == Op::Rem { // MIN % -1 is 0, the machine instruction would stop the program
                            let m = b.ins().icmp_imm_s(IntCC::Equal, y, -1); let one = k!(1); let y2 = b.ins().select(m, one, y); let r = b.ins().srem(x, y2); s!(d, r) }
                        else { if *k == IK::I64 { let p = b.ins().icmp_imm_s(IntCC::Equal, x, i64::MIN); let q = b.ins().icmp_imm_s(IntCC::Equal, y, -1); let c = b.ins().band(p, q); trap!(c, 1, x, y, code, st) } let r = b.ins().sdiv(x, y); if !matches!(k, IK::I64) { let c = small(&mut b, r); trap!(c, 1, x, y, code, st) } s!(d, r) }
                    } else {
                        let (r, c) = match (k, op) { (IK::I64, Op::Add) => b.ins().sadd_overflow(x, y), (IK::I64, Op::Sub) => b.ins().ssub_overflow(x, y), (IK::I64, _) => b.ins().smul_overflow(x, y), (IK::U64, Op::Add) => b.ins().uadd_overflow(x, y), (IK::U64, Op::Sub) => b.ins().usub_overflow(x, y), (IK::U64, _) => b.ins().umul_overflow(x, y),
                            // smaller numbers never leave 64 bits, except u32 * u32, which stays below 2^64 and is caught as negative
                            (_, op) => { let r = match op { Op::Add => b.ins().iadd(x, y), Op::Sub => b.ins().isub(x, y), _ => b.ins().imul(x, y) }; let c = small(&mut b, r); (r, c) } };
                        trap!(c, 1, x, y, code, st); s!(d, r)
                    }
                }
                I::Cmp(op, nk, d, x, y) => { let (x, y) = (g!(x), g!(y)); let u = *nk == NK::I(IK::U64); let r = if *nk == NK::F { let (p, q) = (fl(&mut b, x), fl(&mut b, y)); b.ins().fcmp(match op { Op::Eq => FloatCC::Equal, Op::Ne => FloatCC::NotEqual, Op::Lt => FloatCC::LessThan, Op::Le => FloatCC::LessThanOrEqual, Op::Gt => FloatCC::GreaterThan, _ => FloatCC::GreaterThanOrEqual }, p, q) } else { b.ins().icmp(match (op, u) { (Op::Eq, _) => IntCC::Equal, (Op::Ne, _) => IntCC::NotEqual, (Op::Lt, false) => IntCC::SignedLessThan, (Op::Le, false) => IntCC::SignedLessThanOrEqual, (Op::Gt, false) => IntCC::SignedGreaterThan, (_, false) => IntCC::SignedGreaterThanOrEqual, (Op::Lt, _) => IntCC::UnsignedLessThan, (Op::Le, _) => IntCC::UnsignedLessThanOrEqual, (Op::Gt, _) => IntCC::UnsignedGreaterThan, _ => IntCC::UnsignedGreaterThanOrEqual }, x, y) }; s!(d, b.ins().uextend(I64, r)) }
                I::Neg(NK::F, d, x, _) => { let v = g!(x); let v = fl(&mut b, v); let r = b.ins().fneg(v); s!(d, un(&mut b, r)) }
                I::Neg(NK::I(k), d, x, st) => { let v = g!(x); let c = if matches!(k, IK::U8 | IK::U16 | IK::U32 | IK::U64) { b.ins().icmp_imm_s(IntCC::NotEqual, v, 0) } else { b.ins().icmp_imm_s(IntCC::Equal, v, k.range().0 as i64) }; trap!(c, 1, zero, v, 1 << 8 | kn(NK::I(*k)), st); s!(d, b.ins().ineg(v)) }
                I::Not(d, x) => { let v = g!(x); let r = b.ins().icmp_imm_s(IntCC::Equal, v, 0); s!(d, b.ins().uextend(I64, r)) }
                I::Conv(a, t, d, x, st) => { let v = g!(x); let code = kn(*a) << 8 | kn(*t); match (a, t) {
                    (NK::F, NK::F) => s!(d, v), (NK::I(k), NK::F) => { let r = if *k == IK::U64 { b.ins().fcvt_from_uint(F64, v) } else { b.ins().fcvt_from_sint(F64, v) }; s!(d, un(&mut b, r)) }
                    (NK::I(k), NK::I(t)) => { let c = match (k, t) { (a, b2) if a == b2 => None, (IK::U64, IK::I64) | (_, IK::U64) => Some(b.ins().icmp_imm_s(IntCC::SignedLessThan, v, 0)), (IK::U64, t) => Some(b.ins().icmp_imm_s(IntCC::UnsignedGreaterThan, v, t.range().1 as i64)), (_, IK::I64) => None, (_, t) => { let (lo, hi) = t.range(); let a = b.ins().icmp_imm_s(IntCC::SignedLessThan, v, lo as i64); let c = b.ins().icmp_imm_s(IntCC::SignedGreaterThan, v, hi as i64); Some(b.ins().bor(a, c)) } }; if let Some(c) = c { trap!(c, 2, v, zero, code, st) } s!(d, v) }
                    (NK::F, NK::I(t)) => { let w = fl(&mut b, v); let w = b.ins().trunc(w); let (lo, hi) = t.range(); let (l, h) = (b.ins().f64const(lo as f64), b.ins().f64const((hi + 1) as f64)); let p = b.ins().fcmp(FloatCC::GreaterThanOrEqual, w, l); let q = b.ins().fcmp(FloatCC::LessThan, w, h); let ok = b.ins().band(p, q); let c = b.ins().icmp_imm_s(IntCC::Equal, ok, 0); trap!(c, 2, v, zero, code, st); let r = if *t == IK::U64 { b.ins().fcvt_to_uint_sat(I64, w) } else { b.ins().fcvt_to_sint_sat(I64, w) }; s!(d, r) }
                } }
                I::Call(d, f, a) => { let fr = m.declare_func_in_func(ids[*f as usize], b.func); let mut v = vec![ctx]; for x in a { v.push(g!(x)) } let c = b.ins().call(fr, &v); let r = b.inst_results(c)[0]; check!(); s!(d, r) }
                I::CallV(d, f, a) => { let c = g!(f); let mut v = vec![ctx, c]; for x in a { v.push(g!(x)) } let mut sg = m.make_signature(); sg.params = vec![AbiParam::new(I64); v.len()]; sg.returns.push(AbiParam::new(I64)); let sr = b.import_signature(sg); let t = b.ins().load(I32, mf, c, O_TAG as i32); let t = b.ins().uextend(I64, t); let t = b.ins().ishl_imm_s(t, 3); let tb = b.ins().load(I64, mt, ctx, C_TABLE); let at = b.ins().iadd(tb, t); let p = b.ins().load(I64, mf, at, 0); let c = b.ins().call_indirect(sr, p, &v); let r = b.inst_results(c)[0]; check!(); s!(d, r) }
                I::Rt(d, f, a, st) => { let p = args!(a); let (f, n, st) = (k!(*f), k!(a.len()), k!(*st)); let c = b.ins().call(hr[0], &[ctx, f, p, n, st]); let r = b.inst_results(c)[0]; check!(); s!(d, r) }
                I::New(d, t, mk, a) if a.len() <= 14 && !slow[0] => {
                    // take the next free block of this size; only an empty page needs a call
                    let at = C_NOW + 8 * class(rec_size(a.len())) as i32; let vals: Vec<Value> = a.iter().map(|x| g!(x)).collect(); let page = b.ins().load(I64, mt, ctx, at); let free = b.ins().load(I64, mt, page, P_FREE); let (have, call, done) = (b.create_block(), b.create_block(), b.create_block()); b.append_block_param(done, I64); b.set_cold_block(call); b.ins().brif(free, have, &[], call, &[]);
                    b.switch_to_block(call); let p = args!(a); let (tt, m2, n) = (k!(*t), k!(*mk), k!(a.len())); let c = b.ins().call(hr[1], &[ctx, tt, m2, p, n]); let r = b.inst_results(c)[0]; b.ins().jump(done, &[r.into()]);
                    b.switch_to_block(have); let next = b.ins().load(I64, mf, free, 0); b.ins().store(mt, next, page, P_FREE); let u = b.ins().load(I32, mt, page, P_USED); let u = b.ins().iadd_imm_s(u, 1); b.ins().store(mt, u, page, P_USED);
                    let (h0, h1) = rec_head(a.len(), *t, *mk); let (h0, h1) = (k!(h0), k!(h1)); b.ins().store(mf, h0, free, 0); b.ins().store(mf, h1, free, 8); for (i, v) in vals.iter().enumerate() { b.ins().store(mi, *v, free, (O_FIELDS + 8 * i) as i32); } b.ins().jump(done, &[free.into()]);
                    b.switch_to_block(done); let r = b.block_params(done)[0]; s!(d, r)
                }
                I::New(d, t, mk, a) => { let p = args!(a); let (t, mk, n) = (k!(*t), k!(*mk), k!(a.len())); let c = b.ins().call(hr[1], &[ctx, t, mk, p, n]); let r = b.inst_results(c)[0]; s!(d, r) }
                I::Get(d, x, i) => { let v = g!(x); s!(d, b.ins().load(I64, mi, v, (O_FIELDS + 8 * *i as usize) as i32)) } I::Put(x, i, v) => { let (x, v) = (g!(x), g!(v)); b.ins().store(mi, v, x, (O_FIELDS + 8 * *i as usize) as i32); }
                I::Tag(d, x) => { let v = g!(x); let (im, hp, j) = (b.create_block(), b.create_block(), b.create_block()); b.append_block_param(j, I64); let o = b.ins().band_imm_s(v, 1); b.ins().brif(o, im, &[], hp, &[]); b.switch_to_block(im); let t = b.ins().ushr_imm_s(v, 1); b.ins().jump(j, &[t.into()]); b.switch_to_block(hp); let t = b.ins().load(I32, mf, v, O_TAG as i32); let t = b.ins().uextend(I64, t); b.ins().jump(j, &[t.into()]); b.switch_to_block(j); let r = b.block_params(j)[0]; s!(d, r) }
                I::Uniq(x) => {
                    let v = g!(x); let (call, done) = (b.create_block(), b.create_block()); b.append_block_param(done, I64);
                    if !slow[2] { let (y, c) = (b.create_block(), small_value(&mut b, v)); b.ins().brif(c, done, &[v.into()], y, &[]); b.switch_to_block(y); let r = b.ins().load(I32, mf, v, 0); let c = b.ins().icmp_imm_s(IntCC::Equal, r, 1); b.ins().brif(c, done, &[v.into()], call, &[]) } else { b.ins().jump(call, &[]) };
                    b.switch_to_block(call); let c = b.ins().call(hr[3], &[ctx, v]); let r = b.inst_results(c)[0]; b.ins().jump(done, &[r.into()]); b.switch_to_block(done); let r = b.block_params(done)[0]; s!(x, r)
                }
                I::Len(d, x) => { let v = g!(x); s!(d, b.ins().load(I64, mf, v, O_LEN as i32)) }
                I::At(d, x, i, st, e) => { let (v, i) = (g!(x), g!(i)); if *st != INSIDE { let n = b.ins().load(I64, mf, v, O_LEN as i32); let c = b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, i, n); trap!(c, 0, i, n, 0, st) } let p = b.ins().load(I64, mf, v, O_PTR as i32); let a = place(&mut b, p, i, *e);
                    let r = match *e { ek::U8 => b.ins().uload8(I64, mi, a, 0), ek::I8 => b.ins().sload8(I64, mi, a, 0), ek::U16 => b.ins().uload16(I64, mi, a, 0), ek::I16 => b.ins().sload16(I64, mi, a, 0), ek::U32 => b.ins().uload32(mi, a, 0), ek::I32 => b.ins().sload32(mi, a, 0), _ => b.ins().load(I64, mi, a, 0) }; s!(d, r) }
                I::AtPut(x, i, v, e) => { let (x, i, v) = (g!(x), g!(i), g!(v)); let p = b.ins().load(I64, mf, x, O_PTR as i32); let a = place(&mut b, p, i, *e); put(&mut b, mi, v, a, *e) }
                I::Push(x, v, e) => {
                    let (x, v) = (g!(x), g!(v)); let (call, done) = (b.create_block(), b.create_block());
                    if !slow[1] { b.set_cold_block(call); let fast = b.create_block(); let n = b.ins().load(I64, mf, x, O_LEN as i32); let c = b.ins().load(I64, mf, x, O_CAP as i32); let c = b.ins().icmp(IntCC::UnsignedLessThan, n, c); b.ins().brif(c, fast, &[], call, &[]); b.switch_to_block(fast); let p = b.ins().load(I64, mf, x, O_PTR as i32); let a = place(&mut b, p, n, *e); put(&mut b, mi, v, a, *e); let n = b.ins().iadd_imm_s(n, 1); b.ins().store(mf, n, x, O_LEN as i32); b.ins().jump(done, &[]); } else { b.ins().jump(call, &[]); }
                    b.switch_to_block(call); b.ins().call(hr[5], &[ctx, x, v]); b.ins().jump(done, &[]); b.switch_to_block(done)
                }
                I::Float(o, d, x) => { let v = g!(x); let v = fl(&mut b, v); let r = match o { FO::Sqrt => b.ins().sqrt(v), FO::Floor => b.ins().floor(v), FO::Ceil => b.ins().ceil(v) }; s!(d, un(&mut b, r)) }
                I::Bits(o, nk, d, x, y) => {
                    let (x, y) = (g!(x), g!(y)); let by = if nk.bits() < 64 && matches!(o, BO::Shl | BO::Shr) { b.ins().band_imm_s(y, nk.bits() as i64 - 1) } else { y };
                    let r = match o { BO::And => b.ins().band(x, y), BO::Or => b.ins().bor(x, y), BO::Xor => b.ins().bxor(x, y), BO::Add => b.ins().iadd(x, y), BO::Sub => b.ins().isub(x, y), BO::Mul => b.ins().imul(x, y), BO::Shl => b.ins().ishl(x, by), BO::Shr => if nk.signed() { b.ins().sshr(x, by) } else { b.ins().ushr(x, by) } };
                    let t = match nk.bits() { 8 => I8, 16 => I16, 32 => I32, _ => I64 }; let r = if t == I64 || matches!(o, BO::And | BO::Or | BO::Xor | BO::Shr) { r } else { let r = b.ins().ireduce(t, r); if nk.signed() { b.ins().sextend(I64, r) } else { b.ins().uextend(I64, r) } }; s!(d, r)
                }
                I::Switch(x, lo, to, no) => { let v = g!(x); let v = if *lo == 0 { v } else { let l = k!(*lo); b.ins().isub(v, l) }; let mut w = Switch::new(); for (i, t) in to.iter().enumerate() { if t != no { w.set_entry(i as u128, blocks[*t as usize]) } } w.emit(&mut b, v, blocks[*no as usize]) }
                I::Out(i, v) => { let v = g!(v); b.ins().store(mt, v, ctx, C_OUT + 8 * *i as i32); } I::In(d, i) => s!(d, b.ins().load(I64, mt, ctx, C_OUT + 8 * *i as i32)),
                I::Poll => { let p = b.ins().load(I64, mt, ctx, C_STOP); /* atomic: another thread sets it, and an earlier look must never stand in for this one */ let f = b.ins().atomic_load(I8, MF::trusted(), p); let site = 0u32; trap!(f, 4, zero, zero, 0, &site) }
                I::Jmp(t) => { b.ins().jump(blocks[*t as usize], &[]); } I::Br(x, y, n) => { let v = g!(x); b.ins().brif(v, blocks[*y as usize], &[], blocks[*n as usize], &[]); }
                I::Ret(v) => { let v = g!(v); b.ins().return_(&[v]); }
            }
        }
    }
    b.switch_to_block(out); b.ins().return_(&[zero]); b.seal_all_blocks(); b.finalize(m.target_config());
}
/// Not an object: a small variant, or nothing.
fn small_value(b: &mut FunctionBuilder, v: Value) -> Value { let o = b.ins().band_imm_s(v, 1); let z = b.ins().icmp_imm_s(IntCC::Equal, v, 0); let z = b.ins().uextend(I64, z); b.ins().bor(o, z) }
fn place(b: &mut FunctionBuilder, p: Value, i: Value, e: u8) -> Value { let o = match width(e) { 1 => i, w => b.ins().ishl_imm_s(i, w.trailing_zeros() as i64) }; b.ins().iadd(p, o) }
fn put(b: &mut FunctionBuilder, mf: MF, v: Value, a: Value, e: u8) { match width(e) { 1 => b.ins().istore8(mf, v, a, 0), 2 => b.ins().istore16(mf, v, a, 0), 4 => b.ins().istore32(mf, v, a, 0), _ => b.ins().store(mf, v, a, 0) }; }
