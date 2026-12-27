#![forbid(unsafe_code)]

fn main() {
    let mut args: Vec<String> = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(s) => args.push(s),
            Err(_) => {
                eprintln!("routeposter: error: arguments must be valid UTF-8");
                std::process::exit(2);
            }
        }
    }
    std::process::exit(routeposter::cli::run(&args));
}
