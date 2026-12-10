use std::env;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Err(err) = nimbus::run_cli(&args) {
        eprintln!("error: {}", err);
        std::process::exit(1);
    }
}
