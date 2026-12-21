use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let major: u32 = env::var("CARGO_PKG_VERSION_MAJOR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let minor: u32 = env::var("CARGO_PKG_VERSION_MINOR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let patch: u32 = env::var("CARGO_PKG_VERSION_PATCH")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let generated_rc = out_dir.join("copybox_app_versioned.rc");
    let res_obj = out_dir.join("copybox_res.o");

    // Note: rustc automatically embeds a clean `asInvoker` + `longPathAware` Win32 manifest;
    // adding a second `RT_MANIFEST` resource here triggers MinGW ld `.rsrc merge failure`.
    let rc_content = format!(
        "#include <winver.h>\n\
\n\
1 ICON \"assets/app.ico\"\n\
\n\
VS_VERSION_INFO VERSIONINFO\n\
FILEVERSION     {major},{minor},{patch},0\n\
PRODUCTVERSION  {major},{minor},{patch},0\n\
FILEFLAGSMASK   VS_FFI_FILEFLAGSMASK\n\
FILEFLAGS       0\n\
FILEOS          VOS__WINDOWS32\n\
FILETYPE        VFT_APP\n\
FILESUBTYPE     VFT2_UNKNOWN\n\
BEGIN\n\
    BLOCK \"StringFileInfo\"\n\
    BEGIN\n\
        BLOCK \"040904B0\"\n\
        BEGIN\n\
            VALUE \"CompanyName\",      \"CopyBox\"\n\
            VALUE \"FileDescription\",  \"CopyBox v{pkg_ver} Native Clipboard Manager\"\n\
            VALUE \"FileVersion\",      \"{major}.{minor}.{patch}.0\"\n\
            VALUE \"InternalName\",     \"CopyBox\"\n\
            VALUE \"OriginalFilename\", \"CopyBox.exe\"\n\
            VALUE \"ProductName\",      \"CopyBox\"\n\
            VALUE \"ProductVersion\",   \"{pkg_ver}\"\n\
        END\n\
    END\n\
    BLOCK \"VarFileInfo\"\n\
    BEGIN\n\
        VALUE \"Translation\", 0x0409, 1200\n\
    END\n\
END\n"
    );
    fs::write(&generated_rc, rc_content).expect("write generated versioned .rc");

    let status = Command::new("windres")
        .args([
            "-I",
            manifest_dir.to_str().expect("manifest_dir"),
            "-i",
            generated_rc.to_str().expect("generated_rc"),
            "-o",
            res_obj.to_str().expect("res_obj"),
            "-O",
            "coff",
        ])
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg={}", res_obj.display());
        }
        Ok(s) => {
            println!("cargo:warning=windres exited with status {s}, building without embedded icon");
        }
        Err(e) => {
            println!("cargo:warning=windres not available ({e}), building without embedded icon");
        }
    }
}
