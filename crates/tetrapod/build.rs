//! What Windows shows of `tetrapod.exe`: its icon in Explorer and in the taskbar, its
//! name and its version.

const ICON: &str = "../../assets/icons/icon.ico";

fn main() {
    println!("cargo::rerun-if-changed={ICON}");
    // The system it is built for: `cfg!(windows)` would be the one that builds.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The two versions are those of Cargo.toml. The names would be the one of
        // the package, in small letters.
        winresource::WindowsResource::new()
            .set("ProductName", "Tetrapod")
            .set("FileDescription", "Tetrapod")
            .set_icon(ICON)
            .compile()
            .expect("cannot write the icon and the version of the program");
    }
}
