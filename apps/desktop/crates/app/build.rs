//! What Windows reads from the program file itself: its icon, its version, and
//! which Windows it was made for.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/zeph.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let icon = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/zeph.ico");
    // A nightly version is named by who builds it.
    println!("cargo:rerun-if-env-changed=ZEPH_VERSION");
    let text = env::var("ZEPH_VERSION").or(env::var("CARGO_PKG_VERSION")).unwrap();
    let mut parts: Vec<&str> = text.split(['.', '-']).filter(|p| p.parse::<u16>().is_ok()).collect();
    parts.resize(4, "0");
    let numbers = parts.join(",");
    let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
    fs::write(out.join("zeph.manifest"), MANIFEST).unwrap();
    let list = format!(
        r#"1 ICON "{}"
1 24 "{}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "Zeph"
      VALUE "FileVersion", "{text}"
      VALUE "InternalName", "zeph"
      VALUE "OriginalFilename", "zeph.exe"
      VALUE "ProductName", "Zeph"
      VALUE "ProductVersion", "{text}"
      VALUE "LegalCopyright", ""
      VALUE "CompanyName", "Zeph"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        slashes(&icon),
        slashes(&out.join("zeph.manifest"))
    );
    fs::write(out.join("zeph.rc"), list).unwrap();
    // The one beside the linker, which `dev` names.
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER");
    let tool = env::var("RUSTC_LINKER").ok().filter(|l| l.contains("clang")).map_or("windres".into(), |l| l.replace("clang", "windres"));
    let made = out.join("zeph.o");
    let done = Command::new(&tool).args(["-O", "coff", "-i"]).arg(out.join("zeph.rc")).arg("-o").arg(&made).status();
    assert!(done.is_ok_and(|s| s.success()), "{tool} could not make the icon and the version of the program");
    println!("cargo:rustc-link-arg-bins={}", made.display());
}
