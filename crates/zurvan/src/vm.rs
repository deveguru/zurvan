//! The reference engine: simple and slow. The fast engine must always give the same answer as this one.
use crate::{ast::Op, ir::*, rt::{self, Ctx, IK}};

pub fn arith(op: Op, k: NK, a: u64, b: u64) -> Result<u64, String> {
    match k {
        NK::F => { let (x, y) = (f64::from_bits(a), f64::from_bits(b)); Ok(match op { Op::Add => x + y, Op::Sub => x - y, Op::Mul => x * y, Op::Div => x / y, _ => x % y }.to_bits()) }
        NK::I(k) => { let (x, y) = (k.wide(a as i64), k.wide(b as i64)); if y == 0 && matches!(op, Op::Div | Op::Rem) { return Err("division by zero".into()) } let r = match op { Op::Add => x + y, Op::Sub => x - y, /* two large u64 pass the end of i128 and turn negative, which does not fit either */ Op::Mul => x.wrapping_mul(y), Op::Div => x / y, _ => x % y }; if k.fits(r) { Ok(r as u64) } else { Err(overflow(k)) } }
    }
}
pub fn overflow(k: IK) -> String { format!("the result does not fit in {}", k.name()) }
pub fn conv(f: NK, t: NK, v: u64) -> Result<u64, String> {
    match (f, t) {
        (NK::F, NK::F) => Ok(v), (NK::I(k), NK::F) => Ok((k.wide(v as i64) as f64).to_bits()),
        (NK::I(k), NK::I(t)) => { let x = k.wide(v as i64); if t.fits(x) { Ok(x as u64) } else { Err(format!("{x} does not fit in {}", t.name())) } }
        (NK::F, NK::I(t)) => { let x = f64::from_bits(v); let y = x.trunc(); if y.is_finite() && y.abs() < 1e30 && t.fits(y as i128) { Ok(y as i128 as u64) } else { Err(format!("{x:?} does not fit in {}", t.name())) } }
    }
}
pub fn cmp(op: Op, k: NK, a: u64, b: u64) -> bool {
    fn c<T: PartialOrd>(op: Op, a: T, b: T) -> bool { match op { Op::Eq => a == b, Op::Ne => a != b, Op::Lt => a < b, Op::Le => a <= b, Op::Gt => a > b, _ => a >= b } }
    match k { NK::F => c(op, f64::from_bits(a), f64::from_bits(b)), NK::I(IK::U64) => c(op, a, b), _ => c(op, a as i64, b as i64) }
}
pub fn bits(o: BO, k: IK, a: u64, b: u64) -> u64 {
    let by = b as u32 % k.bits(); k.wrap(match o { BO::And => a & b, BO::Or => a | b, BO::Xor => a ^ b, BO::Add | BO::Step => a.wrapping_add(b), BO::Sub => a.wrapping_sub(b), BO::Mul => a.wrapping_mul(b), BO::Shl => a << by, BO::Shr => if k.signed() { (a as i64 >> by) as u64 } else { a >> by } })
}
pub fn call(c: &mut Ctx, f: u32, args: &[u64]) -> u64 {
    let p = c.prog(); let f = &p.fns[f as usize]; let mut r = vec![0u64; f.regs as usize]; r[..args.len()].copy_from_slice(args);
    if rt::here() < c.limit { return c.fail(rt::TOO_DEEP) }
    let mut b = 0usize;
    'run: loop {
        for i in &f.blocks[b] {
            macro_rules! g { ($x:expr) => { r[*$x as usize] } }
            macro_rules! tr { ($d:expr, $e:expr, $s:expr) => { match $e { Ok(v) => g!($d) = v, Err(m) => { c.site = *$s; return c.fail(m) } } } }
            match i {
                I::Const(d, v) => g!(d) = *v as u64, I::Str(d, s) => g!(d) = unsafe { *c.strs.add(*s as usize) }, I::Mov(d, s) => g!(d) = g!(s), I::Dup(v, _) => { rt::dup(g!(v)); } I::Drop(v, _) => c.release(g!(v)),
                I::Arith(op, k, d, x, y, s) => tr!(d, arith(*op, *k, g!(x), g!(y)), s), I::Cmp(op, k, d, x, y) => g!(d) = cmp(*op, *k, g!(x), g!(y)) as u64,
                I::Neg(k, d, x, s) => match k { NK::F => g!(d) = (-f64::from_bits(g!(x))).to_bits(), k => tr!(d, arith(Op::Sub, *k, 0, g!(x)), s) }, I::Not(d, x) => g!(d) = (g!(x) == 0) as u64, I::Conv(a, t, d, x, s) => tr!(d, conv(*a, *t, g!(x)), s),
                I::Call(d, f, a) => { let v: Vec<u64> = a.iter().map(|x| g!(x)).collect(); let x = call(c, *f, &v); if c.trap != 0 { return 0 } g!(d) = x }
                I::CallV(d, f, a) => { let mut v = vec![g!(f)]; v.extend(a.iter().map(|x| g!(x))); let x = call(c, rt::tag(v[0]) as u32, &v); if c.trap != 0 { return 0 } g!(d) = x }
                I::Rt(d, f, a, s) => { let v: Vec<u64> = a.iter().map(|x| g!(x)).collect(); c.site = *s; let x = rt::TABLE[*f as usize].1(c, &v); c.after(); if c.trap != 0 { return 0 } g!(d) = x }
                I::New(d, t, m, a) => { let v: Vec<u64> = a.iter().map(|x| g!(x)).collect(); g!(d) = c.rec(*t, *m, &v) } I::Get(d, x, i) => g!(d) = rt::fields(g!(x))[*i as usize], I::Put(x, i, v) => rt::fields(g!(x))[*i as usize] = g!(v), I::Tag(d, x) => g!(d) = rt::tag(g!(x)), I::Uniq(d, x, _) => g!(d) = c.h.uniq(g!(x)),
                I::Ptr(d, x) => g!(d) = rt::data(g!(x)), I::Chk(i, n, s) => if g!(i) >= g!(n) { c.site = *s; return out_of_range(c, g!(i), g!(n) as usize) } I::Ld(d, p, i, e) => g!(d) = rt::peek(g!(p), g!(i), *e), I::St(p, i, v, e) => rt::poke(g!(p), g!(i), *e, g!(v)),
                I::Len(d, x) => g!(d) = rt::len(g!(x)) as u64, I::AtPut(x, i, v, _) => rt::set_at(g!(x), g!(i) as usize, g!(v)), I::Push(x, v, _) => c.h.push(g!(x), g!(v)),
                I::Float(o, d, x) => { let x = f64::from_bits(g!(x)); g!(d) = match o { FO::Sqrt => x.sqrt(), FO::Floor => x.floor(), FO::Ceil => x.ceil() }.to_bits() }
                I::Bits(o, k, d, x, y) => g!(d) = bits(*o, *k, g!(x), g!(y)), I::Switch(x, lo, to, no) => { b = *(g!(x) as i64).checked_sub(*lo).and_then(|i| to.get(usize::try_from(i).ok()?)).unwrap_or(no) as usize; continue 'run }
                I::At(d, x, i, s, _) => { let n = rt::len(g!(x)); let i = g!(i); if i >= n as u64 { c.site = *s; return out_of_range(c, i, n) } g!(d) = rt::at(g!(x), i as usize) }
                I::Out(i, v) => c.out[*i as usize] = g!(v), I::In(d, i) => g!(d) = c.out[*i as usize],
                I::Pack(p) => g!(&p.d) = g!(&p.from),
                I::Poll => if c.cancelled() { return c.fail("cancelled") }
                I::Jmp(t) => { b = *t as usize; continue 'run } I::Br(x, y, n) => { b = if g!(x) != 0 { *y } else { *n } as usize; continue 'run } I::Ret(v) => return g!(v),
            }
        }
        unreachable!("block without an end")
    }
}
pub fn out_of_range(c: &mut Ctx, i: u64, n: usize) -> u64 { c.fail(format!("position {} is outside the list, it has {n} element(s)", i as i64)) }
