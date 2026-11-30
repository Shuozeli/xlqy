//! Headless launcher front-end; see `xlqy_launcher_core::cli`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(xlqy_launcher_core::cli::run(&args));
}
