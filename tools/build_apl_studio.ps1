param(
    [string]$OutputPath = ""
)

$ErrorActionPreference = "Stop"

$repo = Split-Path -Parent $PSScriptRoot
$workspace = Split-Path -Parent $repo
$apl = Join-Path $repo "dist\package\apl.exe"
$source = Join-Path $repo "tools\apl_studio.apl"
$run_id = [DateTime]::UtcNow.ToString("yyyyMMdd-HHmmss-ffff")
$nativePackage = Join-Path $workspace (".tmp\apl-studio-native-" + $run_id)
$cargoBuild = Join-Path $workspace ".tmp\apl-studio-cargo-build"
$cargoTarget = Join-Path $workspace ".tmp\apl-studio-cargo-target"

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    # Keep the self-hosted Studio beside the compiler and standard modules.
    # A detached binary cannot resolve include >> datetime (or any other
    # installed library) when it is launched from an arbitrary directory.
    $OutputPath = Join-Path $repo "dist\package\apl_studio.exe"
}

if (-not (Test-Path -LiteralPath $apl)) {
    throw "APL compiler not found: $apl"
}
if (-not (Test-Path -LiteralPath $source)) {
    throw "APL Studio source not found: $source"
}

New-Item -ItemType Directory -Force -Path (Join-Path $workspace ".tmp") | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $OutputPath) | Out-Null

# Keep Cargo's build lock and target artifacts in the portable workspace.
$env:CARGO_BUILD_BUILD_DIR = $cargoBuild
$env:CARGO_TARGET_DIR = $cargoTarget

& $apl compile-auto-release $source $nativePackage
if ($LASTEXITCODE -ne 0) {
    throw "APL native package generation failed with exit code $LASTEXITCODE"
}

& cargo build --release --target-dir $cargoTarget --manifest-path (Join-Path $nativePackage "Cargo.toml")
if ($LASTEXITCODE -ne 0) {
    throw "APL Studio Cargo build failed with exit code $LASTEXITCODE"
}

$built = Join-Path $cargoTarget "release\apl_studio_compiled_native.exe"
if (-not (Test-Path -LiteralPath $built)) {
    throw "APL Studio binary was not produced: $built"
}

Copy-Item -LiteralPath $built -Destination $OutputPath -Force
Write-Host "APL Studio (APL) binary: $OutputPath"
