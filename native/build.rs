fn main() {
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        use std::{env, fs, path::PathBuf};

        const VERSION: &str = env!("CARGO_PKG_VERSION");
        let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src-tauri/icons/icon.ico");
        println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
        let major = env!("CARGO_PKG_VERSION_MAJOR");
        let minor = env!("CARGO_PKG_VERSION_MINOR");
        let patch = env!("CARGO_PKG_VERSION_PATCH");
        let resource = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"))
            .join("scriblers.rc");
        fs::write(
            &resource,
            format!(
                r#"
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Scriblers\0"
            VALUE "FileDescription", "Scriblers\0"
            VALUE "FileVersion", "{VERSION}\0"
            VALUE "OriginalFilename", "scriblers.exe\0"
            VALUE "ProductName", "Scriblers\0"
            VALUE "ProductVersion", "{VERSION}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#,
                icon = icon.display().to_string().replace('\\', "\\\\")
            ),
        )
        .expect("write Scriblers Windows resources");
        embed_resource::compile(&resource, embed_resource::NONE)
            .manifest_required()
            .expect("compile Scriblers Windows resources");
    }
}
