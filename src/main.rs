#![forbid(unsafe_code)]

fn main() {
    let mut args: Vec<String> = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(s) => args.push(s),
            Err(_) => {
                if routeposter::i18n::Lang::from_env().is_zh() {
                    eprintln!("routeposter: 错误：参数必须是有效的 UTF-8");
                } else {
                    eprintln!("routeposter: error: arguments must be valid UTF-8");
                }
                std::process::exit(2);
            }
        }
    }
    std::process::exit(routeposter::cli::run(&args));
}
