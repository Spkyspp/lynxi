// Intègre l'icône et les infos de version dans l'exécutable Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets/lynxeye.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/lynxeye.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
