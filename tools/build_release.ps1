param(
    [string]$Version,
    [string]$DistDirectory,
    [string]$CargoTargetDirectory,
    [string]$CargoBuildDirectory,
    [string]$VendorDirectory
)

$ErrorActionPreference = "Stop"

$root = [System.IO.Path]::GetFullPath(
    (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path))
)
if ([string]::IsNullOrWhiteSpace($Version)) {
    $manifest = Get-Content -LiteralPath (Join-Path $root "Cargo.toml") -Raw
    $match = [regex]::Match(
        $manifest,
        '(?ms)\[workspace\.package\].*?^version\s*=\s*"([^"]+)"'
    )
    if (-not $match.Success) {
        throw "Could not read the workspace version from Cargo.toml."
    }
    $Version = $match.Groups[1].Value
}

if ([string]::IsNullOrWhiteSpace($DistDirectory)) {
    $DistDirectory = Join-Path $root "dist"
} elseif (-not [System.IO.Path]::IsPathRooted($DistDirectory)) {
    $DistDirectory = Join-Path $root $DistDirectory
}
$dist = [System.IO.Path]::GetFullPath($DistDirectory)

if ([string]::IsNullOrWhiteSpace($CargoTargetDirectory)) {
    $CargoTargetDirectory = Join-Path $root "build\release-target"
} elseif (-not [System.IO.Path]::IsPathRooted($CargoTargetDirectory)) {
    $CargoTargetDirectory = Join-Path $root $CargoTargetDirectory
}
$cargoTarget = [System.IO.Path]::GetFullPath($CargoTargetDirectory)
if ([string]::IsNullOrWhiteSpace($CargoBuildDirectory)) {
    $CargoBuildDirectory = $cargoTarget + "-build"
} elseif (-not [System.IO.Path]::IsPathRooted($CargoBuildDirectory)) {
    $CargoBuildDirectory = Join-Path $root $CargoBuildDirectory
}
$cargoBuild = [System.IO.Path]::GetFullPath($CargoBuildDirectory)

$stage = Join-Path $dist "package"
$archive = Join-Path $dist "APL-$Version-windows-x64.zip"
$checksum = "$archive.sha256"

$null = New-Item -ItemType Directory -Path $dist -Force
& (Join-Path $root "tools\clean_stale_binaries.ps1") -Root $root
$resolvedStage = [System.IO.Path]::GetFullPath($stage)
if (-not $resolvedStage.StartsWith($dist + [System.IO.Path]::DirectorySeparatorChar)) {
    throw "Refusing to replace a package directory outside dist: $resolvedStage"
}
if (Test-Path -LiteralPath $resolvedStage) {
    Remove-Item -LiteralPath $resolvedStage -Recurse -Force
}

$previousCargoTarget = $env:CARGO_TARGET_DIR
$previousCargoBuild = $env:CARGO_BUILD_BUILD_DIR
$env:CARGO_TARGET_DIR = $cargoTarget
$env:CARGO_BUILD_BUILD_DIR = $cargoBuild
Push-Location $root
try {
    cargo build --release --locked -p apl -p apl_studio
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo failed to build the APL release binaries."
    }
} finally {
    Pop-Location
}

$libraryOutput = Join-Path $stage "libraries"
$librarySourceOutput = Join-Path $libraryOutput "source"
$compilerOutput = Join-Path $stage "compiler"
$compilerSourceOutput = Join-Path $compilerOutput "std"
$nativeRuntimeOutput = Join-Path $compilerOutput "native-runtime"
$hostCratesOutput = Join-Path $stage "crates"
$exampleOutput = Join-Path $stage "examples"
$documentationOutput = Join-Path $stage "docs"
New-Item -ItemType Directory -Path $librarySourceOutput -Force | Out-Null
New-Item -ItemType Directory -Path $compilerSourceOutput -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $nativeRuntimeOutput "src") -Force | Out-Null
New-Item -ItemType Directory -Path $hostCratesOutput -Force | Out-Null
New-Item -ItemType Directory -Path $exampleOutput -Force | Out-Null
New-Item -ItemType Directory -Path $documentationOutput -Force | Out-Null

$cli = Join-Path $cargoTarget "release\apl.exe"
$studio = Join-Path $cargoTarget "release\apl_studio.exe"
Copy-Item -LiteralPath $cli -Destination (Join-Path $stage "apl.exe")
Copy-Item -LiteralPath $studio -Destination (Join-Path $stage "apl_studio.exe")

# Warm the embedded APL prelude cache once while assembling the release.  Keep
# a shared copy under the selected Cargo target so repeated staging runs can
# reuse it, then copy a snapshot beside the portable CLI for offline users.
$sharedPreludeCache = Join-Path $cargoTarget "apl-prelude-cache"
$packagedPreludeCache = Join-Path $stage "prelude-cache"
New-Item -ItemType Directory -Path $sharedPreludeCache -Force | Out-Null
$previousPreludeCache = $env:APL_PRELUDE_CACHE_DIR
$env:APL_PRELUDE_CACHE_DIR = $sharedPreludeCache
$bootstrapArtifact = Join-Path $packagedPreludeCache "bootstrap_compiler.apllink"
New-Item -ItemType Directory -Path $packagedPreludeCache -Force | Out-Null
& $cli emit-bootstrap-compiler $bootstrapArtifact
if ($LASTEXITCODE -ne 0) {
    throw "Failed to warm the packaged APL prelude cache."
}
# The CLI resolves installed modules from a libraries directory beside itself.
# Populate an isolated compiler-side directory as modules are built so release
# compilation never succeeds by accidentally finding stale workspace artifacts.
$compilerLibraryOutput = [System.IO.Path]::GetFullPath(
    (Join-Path (Split-Path -Parent $cli) "libraries")
)
$cargoTargetPrefix = $cargoTarget.TrimEnd(
    [System.IO.Path]::DirectorySeparatorChar,
    [System.IO.Path]::AltDirectorySeparatorChar
) + [System.IO.Path]::DirectorySeparatorChar
if (-not $compilerLibraryOutput.StartsWith(
    $cargoTargetPrefix,
    [System.StringComparison]::OrdinalIgnoreCase
)) {
    throw "Refusing to replace compiler libraries outside the Cargo target: $compilerLibraryOutput"
}
if (Test-Path -LiteralPath $compilerLibraryOutput) {
    Remove-Item -LiteralPath $compilerLibraryOutput -Recurse -Force
}
New-Item -ItemType Directory -Path $compilerLibraryOutput -Force | Out-Null

$libraries = Get-Content -LiteralPath (Join-Path $root "libraries\release.txt") |
    ForEach-Object { $_.Trim() } |
    Where-Object { $_ -and -not $_.StartsWith("#") }
if ($libraries.Count -ne @($libraries | Select-Object -Unique).Count) {
    throw "libraries/release.txt contains duplicate module names."
}
foreach ($library in $libraries) {
    $source = Join-Path $root "libraries\$library.apl"
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Release module source is missing: $source"
    }
    $artifact = Join-Path $libraryOutput "$library.aplmod"
    & $cli build-lib $source $artifact
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to compile release library '$library'."
    }
    Copy-Item -LiteralPath $artifact -Destination $compilerLibraryOutput -Force
    $sourceDestination = Join-Path $librarySourceOutput "$library.apl"
    [System.IO.File]::Copy($source, $sourceDestination, $true)
    $metadata = Join-Path $root "libraries\$library.metadata.toml"
    if (Test-Path -LiteralPath $metadata) {
        Copy-Item -LiteralPath $metadata -Destination (Join-Path $libraryOutput "$library.metadata.toml") -Force
        Copy-Item -LiteralPath $metadata -Destination (Join-Path $librarySourceOutput "$library.metadata.toml") -Force
        Copy-Item -LiteralPath $metadata -Destination $compilerLibraryOutput -Force
    }
}

Get-ChildItem -LiteralPath (Join-Path $root "std") -Filter "*.apl" -File |
    Copy-Item -Destination $compilerSourceOutput
Copy-Item -LiteralPath (Join-Path $root "crates\apl_native_runtime\Cargo.toml") -Destination $nativeRuntimeOutput
Copy-Item -LiteralPath (Join-Path $root "crates\apl_native_runtime\Cargo.lock") -Destination $nativeRuntimeOutput
Copy-Item -LiteralPath (Join-Path $root "crates\apl_native_runtime\src\lib.rs") -Destination (Join-Path $nativeRuntimeOutput "src")
$runtimePathDependencies = @("apl_raw_memory", "apl_crypto", "apl_windows")
foreach ($dependency in $runtimePathDependencies) {
    $source = Join-Path $root "crates\$dependency"
    $destination = Join-Path $compilerOutput $dependency
    New-Item -ItemType Directory -Path (Join-Path $destination "src") -Force | Out-Null
    $manifest = Get-Content -LiteralPath (Join-Path $source "Cargo.toml") -Raw
    $manifest = $manifest.Replace("edition.workspace = true", 'edition = "2021"')
    $manifest = $manifest.Replace("license.workspace = true", 'license = "MIT"')
    $manifest = $manifest.Replace("version.workspace = true", "version = `"$Version`"")
    Set-Content -LiteralPath (Join-Path $destination "Cargo.toml") -Value ($manifest + "`n[workspace]`n") -Encoding ascii
    Copy-Item -Path (Join-Path $source "src\*") -Destination (Join-Path $destination "src") -Recurse -Force
}
$runtimeManifest = Join-Path $nativeRuntimeOutput "Cargo.toml"
# The native runtime is staged below `compiler/native-runtime`, while the
# host-facing crates are shipped under the package-level `crates/` directory.
# Rewrite only those two path dependencies; the small runtime-boundary crates
# remain beside the runtime under `compiler/`.
$runtimeManifestText = Get-Content -LiteralPath $runtimeManifest -Raw
$runtimeManifestText = $runtimeManifestText.Replace(
    'apl_core = { path = "../apl_core" }',
    'apl_core = { path = "../../crates/apl_core" }'
)
$runtimeManifestText = $runtimeManifestText.Replace(
    'apl_parser = { path = "../apl_parser" }',
    'apl_parser = { path = "../../crates/apl_parser" }'
)
Set-Content -LiteralPath $runtimeManifest -Value $runtimeManifestText -Encoding ascii
Add-Content -LiteralPath $runtimeManifest -Value "`n[workspace]" -Encoding ascii
$hostRuntimeCrates = @(
    "apl_core", "apl_crypto", "apl_ir", "apl_parser", "apl_raw_memory",
    "apl_threads", "apl_windows", "apl_runtime"
)
foreach ($crate in $hostRuntimeCrates) {
    $source = Join-Path $root "crates\$crate"
    $destination = Join-Path $hostCratesOutput $crate
    New-Item -ItemType Directory -Path (Join-Path $destination "src") -Force | Out-Null
    $manifest = Get-Content -LiteralPath (Join-Path $source "Cargo.toml") -Raw
    $manifest = $manifest.Replace("edition.workspace = true", 'edition = "2021"')
    $manifest = $manifest.Replace("license.workspace = true", 'license = "MIT"')
    $manifest = $manifest.Replace("version.workspace = true", "version = `"$Version`"")
    Set-Content -LiteralPath (Join-Path $destination "Cargo.toml") -Value ($manifest + "`n[workspace]`n") -Encoding ascii
    Copy-Item -Path (Join-Path $source "src\*") -Destination (Join-Path $destination "src") -Recurse -Force
}
cargo update --workspace --offline --manifest-path $runtimeManifest | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "Cargo failed to update the portable native runtime lockfile."
}
$vendorOutput = Join-Path $nativeRuntimeOutput "vendor"
if (-not [string]::IsNullOrWhiteSpace($VendorDirectory)) {
    $vendorSource = [System.IO.Path]::GetFullPath($VendorDirectory)
    if (-not (Test-Path -LiteralPath $vendorSource -PathType Container)) {
        throw "Vendor source directory was not found: $vendorSource"
    }
    New-Item -ItemType Directory -Path $vendorOutput -Force | Out-Null
    # `*` omits dotfiles in PowerShell; Cargo needs each package's hidden
    # `.cargo-checksum.json` for an offline directory source.
    Get-ChildItem -LiteralPath $vendorSource -Force |
        Copy-Item -Destination $vendorOutput -Recurse -Force
} else {
    cargo vendor --locked --offline --manifest-path $runtimeManifest $vendorOutput | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo failed to vendor the locked portable native runtime dependencies offline."
    }
}

$absPackage = Join-Path $stage ".abs-build"
& $cli compile-auto-release (Join-Path $root "tools\abs\abs.apl") $absPackage
if ($LASTEXITCODE -ne 0) {
    throw "Failed to compile the APL-owned ABS project tool."
}
$absExecutable = Join-Path $absPackage "target\release\abs_compiled_native.exe"
Copy-Item -LiteralPath $absExecutable -Destination (Join-Path $stage "abs_core.exe")
Copy-Item -LiteralPath (Join-Path $root "tools\abs\abs.cmd") -Destination (Join-Path $stage "abs.cmd")
Remove-Item -LiteralPath $absPackage -Recurse -Force -ErrorAction SilentlyContinue

Get-ChildItem -LiteralPath (Join-Path $root "examples") -Filter "*.apl" -File |
    Copy-Item -Destination $exampleOutput
Copy-Item -LiteralPath (Join-Path $root "examples\platformer.png") -Destination $exampleOutput
New-Item -ItemType Directory -Path (Join-Path $stage "tests\manual") -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $root "tests\manual\studio-rich-editor.png") `
    -Destination (Join-Path $stage "tests\manual")
Copy-Item -Path (Join-Path $root "docs\*") -Destination $documentationOutput -Recurse -Force
Copy-Item -LiteralPath (Join-Path $root "README.md") -Destination $stage
Copy-Item -LiteralPath (Join-Path $root "LICENSE") -Destination $stage

$distributionManifest = @"
format = 1
name = "APL"
version = "$Version"
target = "windows-x64"

[tools]
cli = "apl.exe"
studio = "apl_studio.exe"
abs = "abs.cmd"

[compiler]
self_hosted_source = "compiler/std"
native_runtime = "compiler/native-runtime"
native_vendor = "compiler/native-runtime/vendor"
host_runtime = "crates/apl_runtime"

[libraries]
artifacts = "libraries"
source = "libraries/source"
"@
Set-Content -LiteralPath (Join-Path $stage "apl-distribution.toml") -Value $distributionManifest -Encoding ascii

# Include the cache after all build commands have had a chance to populate it.
New-Item -ItemType Directory -Path $packagedPreludeCache -Force | Out-Null
Get-ChildItem -LiteralPath $sharedPreludeCache -Force |
    Copy-Item -Destination $packagedPreludeCache -Recurse -Force

& (Join-Path $root "tools\verify_package.ps1") -PackageDirectory $stage
if ($LASTEXITCODE -ne 0) {
    throw "APL package verification failed."
}

# PowerShell 5.1's ZIP writer rejects timestamps before the DOS/ZIP epoch.
# Cargo's vendored source tree can legitimately preserve Unix-epoch mtimes;
# normalize only the disposable staging tree before creating the archive.
$zipEpoch = [datetime]::SpecifyKind([datetime]'1980-01-01 00:00:00', [DateTimeKind]::Local)
Get-ChildItem -LiteralPath $stage -Recurse -Force | ForEach-Object {
    if ($_.LastWriteTime -lt $zipEpoch) {
        $_.LastWriteTime = $zipEpoch
    }
    if ($_.CreationTime -lt $zipEpoch) {
        $_.CreationTime = $zipEpoch
    }
    if ($_.LastAccessTime -lt $zipEpoch) {
        $_.LastAccessTime = $zipEpoch
    }
}

if (Test-Path -LiteralPath $archive) {
    Remove-Item -LiteralPath $archive -Force
}
if (Test-Path -LiteralPath $checksum) {
    Remove-Item -LiteralPath $checksum -Force
}
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $archive -CompressionLevel Optimal
$hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
Set-Content -LiteralPath $checksum -Value "$hash  $([System.IO.Path]::GetFileName($archive))" -Encoding ascii

if ($null -eq $previousPreludeCache) {
    Remove-Item Env:APL_PRELUDE_CACHE_DIR -ErrorAction SilentlyContinue
} else {
    $env:APL_PRELUDE_CACHE_DIR = $previousPreludeCache
}
if ($null -eq $previousCargoTarget) {
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
} else {
    $env:CARGO_TARGET_DIR = $previousCargoTarget
}
if ($null -eq $previousCargoBuild) {
    Remove-Item Env:CARGO_BUILD_BUILD_DIR -ErrorAction SilentlyContinue
} else {
    $env:CARGO_BUILD_BUILD_DIR = $previousCargoBuild
}

Write-Host "APL package: $stage"
Write-Host "APL archive: $archive"
Write-Host "SHA-256: $hash"
