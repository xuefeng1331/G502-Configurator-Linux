// Which pictures are built in: your own in assets/mouse, or else the drawn ones.
fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let from = |all: &[&str]| {
        let own = std::env::var_os("G502_DRAWN").is_none() && all.iter().all(|f| std::path::Path::new(&format!("assets/mouse/{f}.png")).exists());
        format!("{dir}/assets/{}", if own { "mouse" } else { "drawn" })
    };
    println!("cargo:rustc-env=PICTURE={}", from(&["mouse", "light-logo", "light-dpi"]));
    println!("cargo:rustc-env=TRAY={}/tray.png", from(&["tray"]));
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=G502_DRAWN");
}
