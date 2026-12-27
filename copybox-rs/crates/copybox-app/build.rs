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

    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    // MinGW-w64 GCC on x86_64 links `default-manifest.o` implicitly (embedding a second RT_MANIFEST
    // triggers `.rsrc merge failure`), whereas 32-bit x86 Zig LLD builds do NOT link
    // `default-manifest.o` — embed `assets/app.manifest` explicitly on x86 so 32-bit binaries get
    // `asInvoker`, `PerMonitorV2`, `longPathAware`, and never trigger UAC VirtualStore!
    let manifest_rc_line = if target_arch == "x86" {
        "1 24 \"assets/app.manifest\"\n"
    } else {
        ""
    };
    let rc_content = format!(
        "#include <winver.h>\n\
\n\
1 ICON \"assets/app.ico\"\n\
{manifest_rc_line}\n\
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

    let windres_target = match target_arch.as_str() {
        "x86" => Some("pe-i386"),
        "x86_64" => Some("pe-x86-64"),
        _ => None,
    };

    let mut windres_cmd = Command::new("windres");
    if let Some(fmt) = windres_target {
        windres_cmd.args(["-F", fmt]);
    }
    let status = windres_cmd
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
