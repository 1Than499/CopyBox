param(
    [string]$Target = "x86_64-unknown-linux-gnu",
    [switch]$BuildRelease
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$ToolsDir = Join-Path $RepoRoot "target\linux-tools"
New-Item -ItemType Directory -Force -Path $ToolsDir | Out-Null

# 1. Ensure Rust target is installed
$installed = (rustup target list --installed) -split "`r?`n" | ForEach-Object { $_.Trim() }
if ($installed -notcontains $Target) {
    Write-Host "[linux] Installing rustup target $Target..." -ForegroundColor Cyan
    rustup target add $Target
    if ($LASTEXITCODE -ne 0) { throw "Failed to install rustup target $Target" }
}

# 2. Locate Zig cross-compiler for bundled SQLite C sources
$zig = $null
$zigCandidates = @(
    "E:\DevTools\zig\zig-x86_64-windows-0.17.1\zig.exe",
    (Get-Command zig -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue)
)
$globZig = Get-ChildItem "E:\DevTools\zig\*\zig.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
if ($globZig) { $zigCandidates += $globZig }
foreach ($cand in $zigCandidates) {
    if ($cand -and (Test-Path $cand)) { $zig = $cand; break }
}
if (-not $zig) {
    throw "Zig compiler not found! Install Zig or add zig.exe to PATH."
}

# 3. Build tiny Rust cc/ar wrappers (safe with paths containing spaces and avoids Zig default UBSan)
$zigTarget = if ($Target -like "aarch64*") { "aarch64-linux-gnu.2.31" } else { "x86_64-linux-gnu.2.31" }
$escapedZig = $zig.Replace('\', '\\')
$wrapperRs = Join-Path $ToolsDir "zig-cc-linux.rs"
$wrapperExe = Join-Path $ToolsDir "zig-cc-linux.exe"
$arCmd = Join-Path $ToolsDir "zig-ar-linux.cmd"

$rsCode = @"
use std::env;
use std::process::{exit, Command};

fn main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let is_compile_only = raw_args.iter().any(|a| a == "-c" || a == "-E");
    let mut args = vec!["cc".to_string(), "-target".to_string(), "$zigTarget".to_string()];
    for a in raw_args {
        if a.starts_with("--target=") || a == "-target" {
            continue;
        }
        args.push(a);
    }
    if is_compile_only {
        args.push("-fno-sanitize=undefined".to_string());
    }
    let st = Command::new("$escapedZig")
        .args(&args)
        .status()
        .expect("spawn zig");
    exit(st.code().unwrap_or(1));
}
"@

if (-not (Test-Path $wrapperRs) -or ((Get-Content $wrapperRs -Raw) -ne $rsCode) -or (-not (Test-Path $wrapperExe))) {
    Set-Content -Path $wrapperRs -Value $rsCode -Encoding UTF8
    rustc -O $wrapperRs -o $wrapperExe
    if ($LASTEXITCODE -ne 0) { throw "Failed to compile zig-cc-linux wrapper" }
}
Set-Content -Path $arCmd -Value "@`"$zig`" ar %*" -Encoding Ascii

$envKey = $Target.Replace('-', '_')
Set-Item -Path "Env:CC_$envKey" -Value $wrapperExe
Set-Item -Path "Env:AR_$envKey" -Value $arCmd
Set-Item -Path "Env:CARGO_TARGET_$($envKey.ToUpper())_LINKER" -Value $wrapperExe

Write-Host "[linux] Using Zig ($zigTarget): $zig" -ForegroundColor Cyan
Push-Location $RepoRoot
try {
    cargo check -p copybox-core -p copybox-platform -p copybox-linux -p copybox-ui -p copybox-app --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Linux cross-check failed with exit code $LASTEXITCODE" }
    Write-Host "[linux] CHECK_OK: copybox-core, copybox-platform, copybox-linux, copybox-ui & copybox-app compile cleanly for $Target!" -ForegroundColor Green

    if ($BuildRelease) {
        Write-Host "[linux] Building release ELF binary for $Target..." -ForegroundColor Cyan
        cargo build --release -p copybox-app --target $Target
        if ($LASTEXITCODE -ne 0) { throw "Linux release build failed with exit code $LASTEXITCODE" }
        $elfPath = Join-Path $RepoRoot "target\$Target\release\CopyBox"
        if (-not (Test-Path $elfPath)) { throw "Expected ELF binary not found at $elfPath" }
        $bytes = [System.IO.File]::ReadAllBytes($elfPath)
        if ($bytes.Length -lt 20 -or $bytes[0] -ne 0x7F -or $bytes[1] -ne 0x45 -or $bytes[2] -ne 0x4C -or $bytes[3] -ne 0x46) {
            throw "Invalid ELF magic header in $elfPath"
        }
        $elfClass = $bytes[4]
        $machine = [System.BitConverter]::ToUInt16($bytes, 18)
        $sizeMb = [Math]::Round($bytes.Length / 1MB, 2)
        if ($elfClass -ne 2 -or $machine -ne 0x003E) {
            throw "Unexpected ELF class/machine in ${elfPath}: class=$elfClass machine=0x$($machine.ToString('X4'))"
        }
        Write-Host "[linux] ELF_OK: $elfPath ($sizeMb MB, ELF64 x86-64, machine=0x003E)" -ForegroundColor Green
    }
} finally {
    Pop-Location
}
