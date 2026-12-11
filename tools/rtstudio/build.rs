fn main() {
    println!("cargo:rerun-if-changed=../../assets/app.rc");
    println!("cargo:rerun-if-changed=../../assets/app.manifest.xml");
    println!("cargo:rerun-if-changed=../../assets/app_icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("../../assets/app.rc", ["rtstudio"], embed_resource::NONE)
            .manifest_required()
            .expect("failed to embed rtstudio application icon and manifest");
    }
}
