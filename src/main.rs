mod codes;
mod memory;
mod model;
mod mouse;
mod picture;
mod settings;
mod ui;
mod worker;

const HELP: &str = "usage: g502 [--demo]\n\n--demo  open the app with a make-believe mouse";

fn main() {
    match std::env::args().nth(1).as_deref() {
        a @ (None | Some("--demo")) => {
            if let Err(e) = ui::run(a.is_some()) {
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
