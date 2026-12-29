param(
    [string]$PackageDirectory,
    [switch]$NativeSmoke
)

$ErrorActionPreference = "Stop"

$previousCargoTargetDirectory = $env:CARGO_TARGET_DIR
$previousCargoBuildDirectory = $env:CARGO_BUILD_BUILD_DIR
$verificationCargoTargetDirectory = Join-Path (
    [System.IO.Path]::GetTempPath()
) ("apl-package-cargo-target-" + [guid]::NewGuid().ToString("N"))
$verificationCargoBuildDirectory = Join-Path (
    [System.IO.Path]::GetTempPath()
) ("apl-package-cargo-build-" + [guid]::NewGuid().ToString("N"))
$env:CARGO_TARGET_DIR = $verificationCargoTargetDirectory
$env:CARGO_BUILD_BUILD_DIR = $verificationCargoBuildDirectory

$root = [System.IO.Path]::GetFullPath(
    (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path))
)
if ([string]::IsNullOrWhiteSpace($PackageDirectory)) {
    $PackageDirectory = Join-Path $root "dist\package"
} elseif (-not [System.IO.Path]::IsPathRooted($PackageDirectory)) {
    $PackageDirectory = Join-Path $root $PackageDirectory
}
$package = [System.IO.Path]::GetFullPath($PackageDirectory)
if (-not (Test-Path -LiteralPath $package -PathType Container)) {
    throw "APL package directory was not found: $package"
}

function Require-File([string]$RelativePath) {
    $path = Join-Path $package $RelativePath
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "APL package is missing '$RelativePath'."
    }
    if ((Get-Item -LiteralPath $path).Length -eq 0) {
        throw "APL package contains an empty '$RelativePath'."
    }
    return $path
}

$requiredFiles = @(
    "apl.exe",
    "apl_studio.exe",
    "abs.cmd",
    "abs_core.exe",
    "apl-distribution.toml",
    "README.md",
    "LICENSE",
    "examples\package_smoke.apl",
    "examples\native_int_loop.apl",
    "examples\threads_spawn.apl",
    "examples\threads_pipeline.apl",
    "examples\platformer_gui.apl",
    "examples\platformer.png",
    "docs\installation.md",
    "docs\manual\README.md",
    "tests\manual\studio-rich-editor.png",
    "compiler\std\bootstrap.apl",
    "compiler\std\lexer.apl",
    "compiler\std\parser.apl",
    "compiler\std\checker.apl",
    "compiler\std\linker.apl",
    "compiler\std\vm.apl",
    "compiler\native-runtime\Cargo.toml",
    "compiler\native-runtime\Cargo.lock",
    "compiler\native-runtime\src\lib.rs",
    "compiler\native-runtime\vendor\serde_json\Cargo.toml",
    "compiler\apl_raw_memory\Cargo.toml",
    "compiler\apl_crypto\Cargo.toml",
    "compiler\apl_windows\Cargo.toml",
    "crates\apl_core\Cargo.toml",
    "crates\apl_crypto\Cargo.toml",
    "crates\apl_ir\Cargo.toml",
    "crates\apl_parser\Cargo.toml",
    "crates\apl_raw_memory\Cargo.toml",
    "crates\apl_threads\Cargo.toml",
    "crates\apl_threads\src\lib.rs",
    "crates\apl_windows\Cargo.toml",
    "crates\apl_runtime\Cargo.toml",
    "crates\apl_runtime\src\lib.rs"
)
foreach ($requiredFile in $requiredFiles) {
    $null = Require-File $requiredFile
}

$manifestPath = Join-Path $package "apl-distribution.toml"
$manifest = Get-Content -LiteralPath $manifestPath -Raw
$manifestEntries = @(
    'format = 1',
    'name = "APL"',
    'target = "windows-x64"',
    'cli = "apl.exe"',
    'studio = "apl_studio.exe"',
    'abs = "abs.cmd"',
    'self_hosted_source = "compiler/std"',
    'native_runtime = "compiler/native-runtime"',
    'native_vendor = "compiler/native-runtime/vendor"',
    'host_runtime = "crates/apl_runtime"',
    'artifacts = "libraries"',
    'source = "libraries/source"'
)
foreach ($entry in $manifestEntries) {
    if (-not $manifest.Contains($entry)) {
        throw "APL distribution manifest is missing '$entry'."
    }
}
if ($manifest -notmatch '(?m)^version = "[^"\r\n]+"\r?$') {
    throw "APL distribution manifest does not contain a version."
}

$runtimeLockPath = Join-Path $package "compiler\native-runtime\Cargo.lock"
$runtimeLock = Get-Content -LiteralPath $runtimeLockPath -Raw
$packageBlocks = [regex]::Matches(
    $runtimeLock,
    '(?ms)^\[\[package\]\]\s*(.*?)(?=^\[\[package\]\]|\z)'
)
$registryPackages = @()
foreach ($packageBlock in $packageBlocks) {
    if ($packageBlock.Value -notmatch '(?m)^source = "registry\+') {
        continue
    }
    $nameMatch = [regex]::Match($packageBlock.Value, '(?m)^name = "([^"]+)"\r?$')
    if (-not $nameMatch.Success) {
        throw "APL native runtime lockfile contains a registry package without a name."
    }
    $registryPackages += $nameMatch.Groups[1].Value
}
if ($registryPackages.Count -eq 0) {
    throw "APL native runtime lockfile does not contain registry dependencies."
}
foreach ($registryPackage in $registryPackages) {
    $null = Require-File ("compiler\native-runtime\vendor\{0}\Cargo.toml" -f $registryPackage)
    $null = Require-File ("compiler\native-runtime\vendor\{0}\.cargo-checksum.json" -f $registryPackage)
}

$libraryDirectory = Join-Path $package "libraries"
$librarySourceDirectory = Join-Path $libraryDirectory "source"
if (-not (Test-Path -LiteralPath $librarySourceDirectory -PathType Container)) {
    throw "APL package is missing the standard library source directory."
}
$librarySources = @(Get-ChildItem -LiteralPath $librarySourceDirectory -Filter "*.apl" -File)
$libraryArtifacts = @(Get-ChildItem -LiteralPath $libraryDirectory -Filter "*.aplmod" -File)
if ($librarySources.Count -eq 0 -or $libraryArtifacts.Count -eq 0) {
    throw "APL package does not contain standard library sources and artifacts."
}
foreach ($source in $librarySources) {
    $null = Require-File ("libraries\{0}.aplmod" -f $source.BaseName)
    $metadata = Join-Path $librarySourceDirectory "$($source.BaseName).metadata.toml"
    if (Test-Path -LiteralPath $metadata -PathType Leaf) {
        $null = Require-File ("libraries\{0}.metadata.toml" -f $source.BaseName)
    }
}
foreach ($artifact in $libraryArtifacts) {
    $null = Require-File ("libraries\source\{0}.apl" -f $artifact.BaseName)
}
if ($librarySources.Count -ne $libraryArtifacts.Count) {
    throw "APL package library source/artifact counts differ: $($librarySources.Count) sources, $($libraryArtifacts.Count) artifacts."
}

# The source/artifact count check alone accepts an old, internally consistent
# package that silently predates a newly released library.  The release list is
# the authoritative Windows-package contract, so verify every named module
# explicitly as well.
$releaseListPath = Join-Path $root "libraries\release.txt"
if (-not (Test-Path -LiteralPath $releaseListPath -PathType Leaf)) {
    throw "APL repository is missing libraries/release.txt."
}
$releaseNames = @(Get-Content -LiteralPath $releaseListPath |
    ForEach-Object { $_.Trim() } |
    Where-Object { $_ -and -not $_.StartsWith("#") })
foreach ($releaseName in $releaseNames) {
    $null = Require-File ("libraries\{0}.aplmod" -f $releaseName)
    $null = Require-File ("libraries\source\{0}.apl" -f $releaseName)
}

$forbiddenFiles = @(Get-ChildItem -LiteralPath $package -Recurse -File | Where-Object {
    $_.Name -match '(?i)\.(bak[0-9]*|tmp|pdb)$'
})
if ($forbiddenFiles.Count -ne 0) {
    $relative = $forbiddenFiles | ForEach-Object {
        $_.FullName.Substring($package.Length + 1)
    }
    throw "APL package contains temporary files: $($relative -join ', ')"
}

$cli = Join-Path $package "apl.exe"
$abs = Join-Path $package "abs.cmd"
$example = Join-Path $package "examples\package_smoke.apl"
Push-Location $package
try {
    $absHello = (& $abs hello 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $absHello -ne "world") {
        throw "Packaged ABS hello failed: '$absHello'"
    }
    $previousErrorAction = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $null = & $abs unknown 2>&1
        $absUnknownExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorAction
    }
    if ($absUnknownExit -ne 2) {
        throw "Packaged ABS did not return exit code 2 for an unknown command."
    }

    $checkOutput = (& $cli --check $example 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) {
        throw "Packaged APL CLI check failed: $checkOutput"
    }
    if ($checkOutput -notmatch 'ok: portable linked program') {
        throw "Packaged APL CLI returned an unexpected check result: $checkOutput"
    }

    $runOutput = ("" | & $cli run $example 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) {
        throw "Packaged APL CLI run failed: $runOutput"
    }
    if ($runOutput -ne "hello world") {
        throw "Packaged APL CLI returned unexpected output: '$runOutput'"
    }

    # Exercise the portable scheduler's guarded parking, ownership handoff,
    # and join path. The two worker instances may finish in either order.
    $pipeline = Join-Path $package "examples\threads_pipeline.apl"
    $pipelineOutput = ("" | & $cli run $pipeline 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) {
        throw "Packaged APL train pipeline failed: $pipelineOutput"
    }
    $pipelineLines = @($pipelineOutput -split '\r?\n')
    $items = @($pipelineLines | Select-Object -Skip 1 | Sort-Object)
    if ($pipelineLines.Count -ne 3 -or $pipelineLines[0] -ne "joined" -or
        $items[0] -ne "A" -or $items[1] -ne "B") {
        throw "Packaged APL train pipeline returned unexpected output: '$pipelineOutput'"
    }
} finally {
    Pop-Location
}

$tempRoot = [System.IO.Path]::GetFullPath((Split-Path -Parent $root))
$threadSmokeDirectory = [System.IO.Path]::GetFullPath(
    (Join-Path $tempRoot ("apl-package-thread-smoke-{0}" -f [guid]::NewGuid().ToString("N")))
)
$tempPrefix = $tempRoot.TrimEnd(
    [System.IO.Path]::DirectorySeparatorChar,
    [System.IO.Path]::AltDirectorySeparatorChar
) + [System.IO.Path]::DirectorySeparatorChar
if (-not $threadSmokeDirectory.StartsWith(
    $tempPrefix,
    [System.StringComparison]::OrdinalIgnoreCase
)) {
    throw "Refusing to create a thread smoke directory outside the APL workspace."
}
$previousTemp = $env:TEMP
$previousTmp = $env:TMP
try {
    New-Item -ItemType Directory -Path $threadSmokeDirectory -Force | Out-Null
    $childTemp = Join-Path $threadSmokeDirectory "tmp"
    New-Item -ItemType Directory -Path $childTemp -Force | Out-Null
    $env:TEMP = $childTemp
    $env:TMP = $childTemp
    $threadSource = Join-Path $threadSmokeDirectory "threads_spawn.apl"
    Copy-Item -LiteralPath (Join-Path $package "examples\threads_spawn.apl") -Destination $threadSource
    $threadBuild = Join-Path $threadSmokeDirectory "build"
    Push-Location $threadSmokeDirectory
    try {
        & $cli compile $threadSource $threadBuild
        if ($LASTEXITCODE -ne 0) {
            throw "Packaged APL CLI failed to compile the thread smoke executable."
        }
    } finally {
        Pop-Location
    }
    $threadExecutable = Join-Path $threadBuild "target\debug\threads_spawn_compiled.exe"
    if (-not (Test-Path -LiteralPath $threadExecutable -PathType Leaf)) {
        throw "Thread smoke executable was not produced at '$threadExecutable'."
    }
    $threadOutput = (& $threadExecutable 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $threadOutput -ne "LWW") {
        throw "Thread smoke executable returned unexpected output: '$threadOutput'"
    }
    $threadImage = [System.Text.Encoding]::ASCII.GetString(
        [System.IO.File]::ReadAllBytes($threadExecutable)
    )
    if (-not $threadImage.Contains("APLBUILD1:Made with APL")) {
        throw "Thread smoke executable is missing the APL build marker."
    }
} finally {
    if ($null -eq $previousTemp) {
        Remove-Item Env:TEMP -ErrorAction SilentlyContinue
    } else {
        $env:TEMP = $previousTemp
    }
    if ($null -eq $previousTmp) {
        Remove-Item Env:TMP -ErrorAction SilentlyContinue
    } else {
        $env:TMP = $previousTmp
    }
    if (Test-Path -LiteralPath $threadSmokeDirectory) {
        Remove-Item -LiteralPath $threadSmokeDirectory -Recurse -Force
    }
}

if ($NativeSmoke) {
    $previousNativeRuntimeDirectory = $env:APL_NATIVE_RUNTIME_DIR
    $env:APL_NATIVE_RUNTIME_DIR = Join-Path $package "compiler\native-runtime"
    $temp = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
    $smokeDirectory = [System.IO.Path]::GetFullPath(
        (Join-Path $temp ("apl-package-native-smoke-{0}" -f [guid]::NewGuid().ToString("N")))
    )
    $tempPrefix = $temp.TrimEnd(
        [System.IO.Path]::DirectorySeparatorChar,
        [System.IO.Path]::AltDirectorySeparatorChar
    ) + [System.IO.Path]::DirectorySeparatorChar
    if (-not $smokeDirectory.StartsWith(
        $tempPrefix,
        [System.StringComparison]::OrdinalIgnoreCase
    )) {
        throw "Refusing to create a native smoke directory outside the system temp directory."
    }

    try {
        Push-Location $package
        try {
            & $cli compile-native $example $smokeDirectory
            if ($LASTEXITCODE -ne 0) {
                throw "Packaged APL CLI failed to compile the native smoke executable."
            }
        } finally {
            Pop-Location
        }

        $nativeExecutable = Join-Path $smokeDirectory "target\debug\package_smoke_compiled_native.exe"
        if (-not (Test-Path -LiteralPath $nativeExecutable -PathType Leaf)) {
            throw "Native smoke executable was not produced at '$nativeExecutable'."
        }
        $nativeOutput = (& $nativeExecutable 2>&1 | Out-String).Trim()
        if ($LASTEXITCODE -ne 0) {
            throw "Native smoke executable failed with exit code $LASTEXITCODE."
        }
        if ($nativeOutput -ne "hello world") {
            throw "Native smoke executable returned unexpected output: '$nativeOutput'"
        }

        Push-Location $package
        try {
            & $cli compile-native-release $example $smokeDirectory
            if ($LASTEXITCODE -ne 0) {
                throw "Packaged APL CLI failed to compile the release smoke executable."
            }
        } finally {
            Pop-Location
        }
        $releaseExecutable = Join-Path $smokeDirectory "target\release\package_smoke_compiled_native.exe"
        if (-not (Test-Path -LiteralPath $releaseExecutable -PathType Leaf)) {
            throw "Release smoke executable was not produced at '$releaseExecutable'."
        }
        $releaseOutput = (& $releaseExecutable 2>&1 | Out-String).Trim()
        if ($LASTEXITCODE -ne 0 -or $releaseOutput -ne "hello world") {
            throw "Release smoke executable returned unexpected output: '$releaseOutput'"
        }

        $typedExample = Join-Path $package "examples\native_int_loop.apl"
        $typedDirectory = Join-Path $smokeDirectory "typed"
        Push-Location $package
        try {
            & $cli compile-native-release $typedExample $typedDirectory
            if ($LASTEXITCODE -ne 0) {
                throw "Packaged APL CLI failed to compile the typed native smoke executable."
            }
        } finally {
            Pop-Location
        }
        $typedExecutable = Join-Path $typedDirectory "target\release\native_int_loop_compiled_native.exe"
        if (-not (Test-Path -LiteralPath $typedExecutable -PathType Leaf)) {
            throw "Typed smoke executable was not produced at '$typedExecutable'."
        }
        $typedOutput = (& $typedExecutable 2>&1 | Out-String).Trim()
        if ($LASTEXITCODE -ne 0 -or $typedOutput -ne "2000000") {
            throw "Typed smoke executable returned unexpected output: '$typedOutput'"
        }
    } finally {
        if ($null -eq $previousNativeRuntimeDirectory) {
            Remove-Item Env:APL_NATIVE_RUNTIME_DIR -ErrorAction SilentlyContinue
        } else {
            $env:APL_NATIVE_RUNTIME_DIR = $previousNativeRuntimeDirectory
        }
        if (Test-Path -LiteralPath $smokeDirectory) {
            Remove-Item -LiteralPath $smokeDirectory -Recurse -Force
        }
    }
}

if ($null -eq $previousCargoBuildDirectory) {
    Remove-Item Env:CARGO_BUILD_BUILD_DIR -ErrorAction SilentlyContinue
} else {
    $env:CARGO_BUILD_BUILD_DIR = $previousCargoBuildDirectory
}
if ($null -eq $previousCargoTargetDirectory) {
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
} else {
    $env:CARGO_TARGET_DIR = $previousCargoTargetDirectory
}
if (Test-Path -LiteralPath $verificationCargoTargetDirectory) {
    Remove-Item -LiteralPath $verificationCargoTargetDirectory -Recurse -Force -ErrorAction SilentlyContinue
}
if (Test-Path -LiteralPath $verificationCargoBuildDirectory) {
    Remove-Item -LiteralPath $verificationCargoBuildDirectory -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "APL package verification: OK"
Write-Host "Package: $package"
Write-Host "Libraries: $($libraryArtifacts.Count)"
Write-Host "Vendored crates: $($registryPackages.Count)"
Write-Host "Native smoke: $([bool]$NativeSmoke)"
