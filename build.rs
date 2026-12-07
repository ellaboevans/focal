//! On Windows, give the programs Focal's icon and version details, which
//! File Explorer, Task Manager, the Start menu and "Installed apps" show.
//! Nothing to do on macOS: the app bundle carries them (scripts/build-app.sh).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/focal.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        #[cfg(windows)]
        windows_resources();
    }
}

#[cfg(windows)]
fn windows_resources() {
    use std::path::PathBuf;
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    // Four numbers: major, minor, patch, 0 (a pre-release suffix is dropped).
    let mut parts: Vec<u16> = version.split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    let numbers = parts.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let icon = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets").join("focal.ico");
    let icon = icon.display().to_string().replace('\\', "\\\\");
    // No #include: the constants are written out (VS_FF_*, VOS_NT_WINDOWS32,
    // VFT_APP), so no SDK include path is needed.
    let rc = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEFLAGSMASK 0x3f
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x1
FILESUBTYPE 0x0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Focal\0"
      VALUE "FileDescription", "Focal\0"
      VALUE "FileVersion", "{version}\0"
      VALUE "InternalName", "focal\0"
      VALUE "LegalCopyright", "MIT License\0"
      VALUE "OriginalFilename", "focal.exe\0"
      VALUE "ProductName", "Focal\0"
      VALUE "ProductVersion", "{version}\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("focal.rc");
    std::fs::write(&path, rc).unwrap();
    embed_resource::compile(&path, embed_resource::NONE).manifest_optional().unwrap();
}
