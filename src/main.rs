mod apps;
mod codes;
mod follow;
mod memory;
mod model;
mod mouse;
mod picture;
mod settings;
mod setup;
mod tray;
mod ui;
mod watch;
mod worker;

const HELP: &str = "usage: g502 [--watch] [--demo]\n\n--watch  only the background part, without a window\n--demo   with a make-believe mouse";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|b| b == a);
    let done = if has("--help") || has("-h") {
        println!("{HELP}");
        Ok(())
    } else if let Some(other) = args.iter().find(|a| !["--demo", "--watch"].contains(&a.as_str())) {
        Err(format!("unknown option {other}\n{HELP}"))
    } else if has("--watch") {
        watch::run(has("--demo"))
    } else {
        ui::run(has("--demo"))
    };
    if let Err(e) = done {
        eprintln!("g502: {e}");
        std::process::exit(1);
    }
}
