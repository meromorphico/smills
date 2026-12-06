fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_embedded_payload)");
    let payload = std::path::Path::new("payload/smills-nsis-setup.exe");
    println!("cargo:rerun-if-changed=payload/smills-nsis-setup.exe");
    if payload.is_file() {
        println!("cargo:rustc-cfg=has_embedded_payload");
    }
    tauri_build::build();
}
