//! Packs the licence list (`assets/licences.json`, 1.3 MB of text) to under a tenth of its size for
//! `app::licences`, and embeds the app icon (`assets/icon/icon.ico`) in the Windows program. GPUI loads icon resource
//! 1 for its windows, so the same resource is the window and taskbar icon. Where no resource
//! compiler is found (a cross build without `windres`), the build goes on without the icon.

use std::io::Write as _;

fn main() {
    println!("cargo:rerun-if-changed=assets/licences.json");
    if let Err(e) = pack_licences() {
        println!("cargo:error=the licence list was not packed: {e}");
    }
    println!("cargo:rerun-if-changed=assets/icon/git-eze.rc");
    println!("cargo:rerun-if-changed=assets/icon/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if let Err(e) =
        embed_resource::compile("assets/icon/git-eze.rc", embed_resource::NONE).manifest_optional()
    {
        println!("cargo:warning=the app icon was not embedded: {e}");
    }
}

fn pack_licences() -> std::io::Result<()> {
    let out = std::env::var_os("OUT_DIR").ok_or(std::io::ErrorKind::NotFound)?;
    let out = std::fs::File::create(std::path::Path::new(&out).join("licences.json.z"))?;
    let mut packed = flate2::write::ZlibEncoder::new(out, flate2::Compression::best());
    packed.write_all(&std::fs::read("assets/licences.json")?)?;
    packed.finish()?;
    Ok(())
}
