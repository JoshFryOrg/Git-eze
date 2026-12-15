//! Embeds the app icon (`assets/icon/icon.ico`) in the Windows program. GPUI loads icon resource
//! 1 for its windows, so the same resource is the window and taskbar icon. Where no resource
//! compiler is found (a cross build without `windres`), the build goes on without the icon.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/rustygit.rc");
    println!("cargo:rerun-if-changed=assets/icon/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(e) =
        embed_resource::compile("assets/icon/rustygit.rc", embed_resource::NONE).manifest_optional()
    {
        println!("cargo:warning=the app icon was not embedded: {e}");
    }
}
