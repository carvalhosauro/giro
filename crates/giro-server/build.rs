fn main() {
    println!("cargo::rustc-check-cfg=cfg(giro_web)");
    println!("cargo::rerun-if-changed=../../web/dist");
    if std::path::Path::new("../../web/dist/app.js").is_file() {
        println!("cargo::rustc-cfg=giro_web");
    }
}
