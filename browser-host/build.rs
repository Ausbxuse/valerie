//! The CEF directory is baked in twice: as the binary's RUNPATH (so libcef.so
//! loads from it, wherever valerie-browser is started from) and as
//! VALERIE_BUILD_CEF_DIR (resources and locales are read from it).
fn main() {
    println!("cargo::rerun-if-env-changed=CEF_PATH");
    if let Ok(p) = std::env::var("CEF_PATH") {
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,{p}");
        println!("cargo::rustc-env=VALERIE_BUILD_CEF_DIR={p}");
    }
}
