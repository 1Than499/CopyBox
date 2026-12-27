param(
    [switch]$Test,
    [switch]$NoRelease,
    [string]$ZigPath = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$Target = "i686-pc-windows-gnu"

function Resolve-ZigExe {
    param([string]$Hint)
    if ($Hint -and (Test-Path $Hint)) { return (Resolve-Path $Hint).Path }
    $cmd = Get-Command zig -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($pattern in @(
        "E:\DevTools\zig\zig-*\zig.exe",
        "C:\zig\zig.exe",
        "$env:LOCALAPPDATA\Programs\zig\zig.exe"
    )) {
        $found = Get-Item $pattern -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

$mingw32 = Get-Command i686-w64-mingw32-gcc -ErrorAction SilentlyContinue
if ($mingw32) {
    $env:CC_i686_pc_windows_gnu = $mingw32.Source
    $env:CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER = $mingw32.Source
    $ar32 = Get-Command i686-w64-mingw32-ar -ErrorAction SilentlyContinue
    if ($ar32) { $env:AR_i686_pc_windows_gnu = $ar32.Source }
    Write-Host "[x86] Using MinGW-w64 32-bit toolchain: $($mingw32.Source)" -ForegroundColor Cyan
} else {
    $zig = Resolve-ZigExe -Hint $ZigPath
    if (-not $zig) {
        throw "No 32-bit Windows GNU toolchain found. Install i686-w64-mingw32-gcc or Zig (or pass -ZigPath)."
    }
    $toolsDir = Join-Path $RepoRoot "target\i686-tools"
    New-Item -ItemType Directory -Force -Path $toolsDir | Out-Null
    $wrapperRs = Join-Path $toolsDir "zig_cc_x86.rs"
    $wrapperExe = Join-Path $toolsDir "zig-cc-x86.exe"
    $arCmd = Join-Path $toolsDir "zig-ar-x86.cmd"
    $ehShimC = Join-Path $toolsDir "eh_frame_shim.c"
    $ehShimObj = Join-Path $toolsDir "eh_frame_shim.o"

    $shimCode = @"
extern void __register_frame(const void *fde);
extern void __deregister_frame(const void *fde);
void __register_frame_info(const void *begin, void *ob) {
    (void)ob;
    if (begin) __register_frame(begin);
}
void *__deregister_frame_info(const void *begin) {
    if (begin) __deregister_frame(begin);
    return (void *)0;
}
"@
    if (-not (Test-Path $ehShimC) -or ((Get-Content $ehShimC -Raw) -ne $shimCode) -or (-not (Test-Path $ehShimObj))) {
        Set-Content -Path $ehShimC -Value $shimCode -Encoding Ascii
        & $zig cc -target x86-windows-gnu -O2 -c $ehShimC -o $ehShimObj
        if ($LASTEXITCODE -ne 0) { throw "Failed to compile eh_frame_shim.o" }
    }

    $escapedZig = $zig.Replace('\', '\\')
    $escapedShim = $ehShimObj.Replace('\', '\\')
    $rsCode = @"
use std::fs;
use std::path::PathBuf;
use std::process::{exit, Command};

fn rewrite_arg(s: &str) -> Option<String> {
    let t = s.trim().trim_matches('"');
    if matches!(
        t,
        "-Wl,--large-address-aware"
            | "--large-address-aware"
            | "-Wl,--disable-auto-image-base"
            | "--disable-auto-image-base"
            | "-Wl,--enable-auto-image-base"
            | "-Wl,-Bdynamic"
            | "-Wl,-Bstatic"
            | "-nodefaultlibs"
            | "-lgcc"
            | "-l:libpthread.a"
            | "-lmsvcrt"
            | "-lmingwex"
            | "-lmingw32"
    ) {
        return None;
    }
    if t == "-lgcc_eh" {
        return Some("-lunwind".to_string());
    }
    if t == "-lsynchronization" {
        return Some("-lapi-ms-win-core-synch-l1-2-0".to_string());
    }
    Some(s.to_string())
}

fn main() {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    let mut temp_rsps: Vec<PathBuf> = Vec::new();
    args.push("cc".into());
    args.push("-target".into());
    args.push("x86-windows-gnu".into());
    let mut skip_next = false;
    let mut is_compile_only = false;
    for (idx, a) in std::env::args_os().skip(1).enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        let s = a.to_string_lossy();
        if s == "-c" || s == "-E" || s == "-S" || s == "--version" || s == "-v" {
            is_compile_only = true;
        }
        if s == "-target" || s == "--target" {
            skip_next = true;
            continue;
        }
        if s.starts_with("--target=") || s.starts_with("-target=") {
            continue;
        }
        if let Some(rsp_path) = s.strip_prefix('@') {
            if let Ok(content) = fs::read_to_string(rsp_path) {
                let filtered: Vec<String> = content
                    .lines()
                    .filter_map(rewrite_arg)
                    .collect();
                let mut new_rsp = PathBuf::from(rsp_path);
                let fname = new_rsp
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("rsp_{idx}"));
                new_rsp.set_file_name(format!("{fname}.zig_filtered_{idx}"));
                if fs::write(&new_rsp, filtered.join("\n")).is_ok() {
                    let mut arg = std::ffi::OsString::from("@");
                    arg.push(&new_rsp);
                    args.push(arg);
                    temp_rsps.push(new_rsp);
                    continue;
                }
            }
        }
        match rewrite_arg(&s) {
            Some(rewritten) => args.push(rewritten.into()),
            None => continue,
        }
    }
    if is_compile_only {
        args.push("-fno-sanitize=undefined".into());
    } else {
        args.push("$escapedShim".into());
    }
    let st = Command::new("$escapedZig")
        .args(&args)
        .status()
        .expect("spawn zig");
    for p in temp_rsps {
        let _ = fs::remove_file(p);
    }
    exit(st.code().unwrap_or(1));
}
"@
    if (-not (Test-Path $wrapperRs) -or ((Get-Content $wrapperRs -Raw) -ne $rsCode) -or (-not (Test-Path $wrapperExe))) {
        Set-Content -Path $wrapperRs -Value $rsCode -Encoding UTF8
        rustc -O $wrapperRs -o $wrapperExe
        if ($LASTEXITCODE -ne 0) { throw "Failed to compile zig-cc-x86 wrapper" }
    }
    Set-Content -Path $arCmd -Value "@`"$zig`" ar %*" -Encoding Ascii

    $env:CC_i686_pc_windows_gnu = $wrapperExe
    $env:AR_i686_pc_windows_gnu = $arCmd
    $env:CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER = $wrapperExe
    Write-Host "[x86] Using Zig cross-compiler: $zig" -ForegroundColor Cyan
}

Push-Location $RepoRoot
try {
    if ($Test) {
        Write-Host "[x86] Running workspace unit tests ($Target)..." -ForegroundColor Yellow
        cargo test --workspace --target $Target -- --test-threads=4
        if ($LASTEXITCODE -ne 0) { throw "32-bit unit tests failed with exit code $LASTEXITCODE" }
    }
    if (-not $NoRelease) {
        Write-Host "[x86] Building Release binary ($Target)..." -ForegroundColor Yellow
        cargo build --release -p copybox-app --target $Target
        if ($LASTEXITCODE -ne 0) { throw "32-bit release build failed with exit code $LASTEXITCODE" }
        $exe = Join-Path $RepoRoot "target\$Target\release\CopyBox.exe"
        # Ensure PE32 IMAGE_FILE_LARGE_ADDRESS_AWARE (0x0020) bit is set even when linked via Zig LLD
        $bytes = [System.IO.File]::ReadAllBytes($exe)
        $peOff = [BitConverter]::ToInt32($bytes, 0x3C)
        $machine = [BitConverter]::ToUInt16($bytes, $peOff + 4)
        if ($machine -ne 0x014C) {
            throw ("Expected PE32 i386 (0x014C), got 0x{0:X4}" -f $machine)
        }
        $chars = [BitConverter]::ToUInt16($bytes, $peOff + 22)
        if (($chars -band 0x0020) -eq 0) {
            $newChars = [uint16]($chars -bor 0x0020)
            $cb = [BitConverter]::GetBytes($newChars)
            $bytes[$peOff + 22] = $cb[0]
            $bytes[$peOff + 23] = $cb[1]
            # Clear Optional Header CheckSum (offset +24+64) if non-zero so PE checksum stays valid
            $chkOff = $peOff + 24 + 64
            if ($chkOff + 4 -le $bytes.Length) {
                $bytes[$chkOff] = 0; $bytes[$chkOff + 1] = 0; $bytes[$chkOff + 2] = 0; $bytes[$chkOff + 3] = 0
            }
            [System.IO.File]::WriteAllBytes($exe, $bytes)
        }
        # Gate check: verify `.rsrc` contains RT_MANIFEST (type ID = 24) to prevent UAC VirtualStore!
        $numSec = [BitConverter]::ToUInt16($bytes, $peOff + 6)
        $optSize = [BitConverter]::ToUInt16($bytes, $peOff + 20)
        $secStart = $peOff + 24 + $optSize
        $hasManifest = $false
        for ($i = 0; $i -lt $numSec; $i++) {
            $sOff = $secStart + $i * 40
            $sName = [System.Text.Encoding]::ASCII.GetString($bytes, $sOff, 8).Trim([char]0)
            if ($sName -eq '.rsrc') {
                $rawPtr = [BitConverter]::ToUInt32($bytes, $sOff + 20)
                $namedCnt = [BitConverter]::ToUInt16($bytes, $rawPtr + 12)
                $idCnt = [BitConverter]::ToUInt16($bytes, $rawPtr + 14)
                $entryBase = $rawPtr + 16 + ($namedCnt * 8)
                for ($j = 0; $j -lt $idCnt; $j++) {
                    $typeId = [BitConverter]::ToUInt32($bytes, $entryBase + $j * 8)
                    if ($typeId -eq 24) { $hasManifest = $true; break }
                }
                break
            }
        }
        if (-not $hasManifest) {
            throw "32-bit PE32 binary is missing embedded RT_MANIFEST (24) in .rsrc!"
        }
        $fi = Get-Item $exe
        $sha = (Get-FileHash $exe -Algorithm SHA256).Hash
        Write-Host ("[x86] Built PE32 (0x{0:X4}, LAA=True, RT_MANIFEST=True): {1} ({2} bytes, SHA256={3})" -f $machine, $exe, $fi.Length, $sha) -ForegroundColor Green
    }
} finally {
    Pop-Location
}
