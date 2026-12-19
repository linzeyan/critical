fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_resources();
    }
}

#[cfg(windows)]
fn windows_resources() {
    use std::path::PathBuf;

    let env = |key: &str| std::env::var(key).unwrap();
    let version = env("CARGO_PKG_VERSION");
    let numeric = format!(
        "{},{},{},0",
        env("CARGO_PKG_VERSION_MAJOR"),
        env("CARGO_PKG_VERSION_MINOR"),
        env("CARGO_PKG_VERSION_PATCH")
    );
    let icon = PathBuf::from(env("CARGO_MANIFEST_DIR"))
        .join("../../packaging/windows/critical.ico")
        .to_string_lossy()
        .replace('\\', "/");
    println!("cargo:rerun-if-changed=../../packaging/windows/critical.ico");

    let rc = format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Critical gpui"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "critical-gpui"
      VALUE "OriginalFilename", "critical-gpui.exe"
      VALUE "ProductName", "Critical gpui"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = PathBuf::from(env("OUT_DIR")).join("critical-gpui.rc");
    std::fs::write(&path, rc).expect("write critical-gpui.rc");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_required()
        .expect("embed the Windows resources");
}

#[cfg(not(windows))]
fn windows_resources() {
    panic!("the Windows exe embeds its icon with rc.exe: build it on Windows");
}
