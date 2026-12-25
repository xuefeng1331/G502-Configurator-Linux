mod model;
mod picture;
mod settings;
mod ui;

const HELP: &str = "usage: g502    open the app";

fn main() {
    match std::env::args().nth(1).as_deref() {
        None => {
            if let Err(e) = ui::run() {
                eprintln!("g502: {e}");
                std::process::exit(1);
            }
        }
        Some("--help" | "-h") => println!("{HELP}"),
        Some(other) => {
            eprintln!("g502: unknown option {other}\n{HELP}");
            std::process::exit(1);
        }
    }
}
