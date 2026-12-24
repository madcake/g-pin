fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/windows_icon.rc");
    println!("cargo:rerun-if-changed=assets/app_icon.ico");

    #[cfg(target_os = "windows")]
    {
        embed_resource::compile("assets/windows_icon.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("Не удалось скомпилировать Windows icon resource");
    }
}
