// Which picture of the mouse is built in: your own in assets/mouse, or else the drawn one.
fn main() {
    let own = ["mouse", "light-logo", "light-dpi"].iter().all(|f| std::path::Path::new(&format!("assets/mouse/{f}.png")).exists());
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-env=PICTURE={dir}/assets/{}", if own && std::env::var_os("G502_DRAWN").is_none() { "mouse" } else { "drawn" });
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=G502_DRAWN");
}
