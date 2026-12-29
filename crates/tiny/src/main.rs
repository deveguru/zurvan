//! A finished program that needs only the small runtime. `zurvan build` puts the program behind this file.
#[global_allocator] static ALLOC: zurvan::memory::Alloc = zurvan::memory::Alloc;
fn main() {
    zurvan::memory::pieces(false); let end = |m: String| -> ! { eprintln!("error: {m}"); std::process::exit(2) }; if let Err(e) = zurvan::cgi::load_env() { end(e) }
    let me = std::env::current_exe().ok().or_else(|| std::env::args_os().next().map(Into::into)); match me.and_then(|p| zurvan::image::read(&p)) { Some(Ok(l)) => std::process::exit(zurvan::run::main(&l, std::env::args().skip(1).collect())), Some(Err(e)) => end(e), None => end("this file holds no program".into()) }
}
