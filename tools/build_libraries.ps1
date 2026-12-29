param(
    [string]$OutputDirectory,
    [string]$CliPath,
    [string]$CompilerDirectory,
    [switch]$ReleaseOnly,
    [Alias("Library")]
    [string[]]$RequestedLibrary
)

$ErrorActionPreference = "Stop"

$root = [System.IO.Path]::GetFullPath(
    (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path))
)
if ([string]::IsNullOrWhiteSpace($OutputDirectory)) {
    $OutputDirectory = Join-Path $root "build\libraries"
} elseif (-not [System.IO.Path]::IsPathRooted($OutputDirectory)) {
    $OutputDirectory = Join-Path $root $OutputDirectory
}
$OutputDirectory = [System.IO.Path]::GetFullPath($OutputDirectory)
if ($ReleaseOnly -and $RequestedLibrary.Count -gt 0) {
    throw "-ReleaseOnly and -Library cannot be used together."
}

$cleanupCompilerDirectory = $false
if ([string]::IsNullOrWhiteSpace($CompilerDirectory)) {
    $CompilerDirectory = Join-Path ([System.IO.Path]::GetTempPath()) (
        "apl-library-compiler-" + [guid]::NewGuid().ToString("N")
    )
    $cleanupCompilerDirectory = $true
} elseif (-not [System.IO.Path]::IsPathRooted($CompilerDirectory)) {
    $CompilerDirectory = Join-Path $root $CompilerDirectory
}
$CompilerDirectory = [System.IO.Path]::GetFullPath($CompilerDirectory)

if ([string]::IsNullOrWhiteSpace($CliPath)) {
    $CliPath = Join-Path $root "target\release\apl.exe"
} elseif (-not [System.IO.Path]::IsPathRooted($CliPath)) {
    $CliPath = Join-Path $root $CliPath
}
$sourceCli = [System.IO.Path]::GetFullPath($CliPath)
if (-not (Test-Path -LiteralPath $sourceCli)) {
    if ($PSBoundParameters.ContainsKey("CliPath")) {
        throw "APL CLI was not found at '$sourceCli'."
    }
    Push-Location $root
    try {
        cargo build --release -p apl
        if ($LASTEXITCODE -ne 0) {
            throw "Cargo failed to build the APL CLI."
        }
    } finally {
        Pop-Location
    }
}

New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
try {
    $compilerHost = $CompilerDirectory
    $compilerLibraries = Join-Path $compilerHost "libraries"
    New-Item -ItemType Directory -Path $compilerHost -Force | Out-Null
    if (Test-Path -LiteralPath $compilerLibraries) {
        Remove-Item -LiteralPath $compilerLibraries -Recurse -Force
    }
    New-Item -ItemType Directory -Path $compilerLibraries -Force | Out-Null
    $cli = Join-Path $compilerHost "apl.exe"
    Copy-Item -LiteralPath $sourceCli -Destination $cli -Force

$librarySources = @{}
$libraryDependencies = @{}
$releaseNames = @()
if ($ReleaseOnly) {
    $releaseNames = @(Get-Content -LiteralPath (Join-Path $root "libraries\release.txt") |
        ForEach-Object { $_.Trim() } |
        Where-Object { $_ -and -not $_.StartsWith("#") })
}
Get-ChildItem -LiteralPath (Join-Path $root "libraries") -Filter "*.apl" -File |
    Sort-Object Name |
    ForEach-Object {
        if ($ReleaseOnly -and $releaseNames -notcontains $_.BaseName) {
            return
        }
        $sourceText = Get-Content -LiteralPath $_.FullName -Raw
        # A file with an entry point is an executable example or unfinished
        # scratch program, not a distributable module.  Keep it in
        # `libraries/` for its author, but never let it block a package build.
        if ($sourceText -match '\bstd::main\s*\(') {
            Write-Warning "Skipping executable source '$($_.Name)' while building libraries."
            return
        }
        $librarySources[$_.BaseName] = $_.FullName
        $libraryDependencies[$_.BaseName] = @()
    }
if ($ReleaseOnly) {
    foreach ($name in $releaseNames) {
        if (-not $librarySources.ContainsKey($name)) {
            throw "Release module source is missing or cannot be packaged: $name"
        }
    }
}

foreach ($library in $librarySources.Keys) {
    $metadata = Join-Path $root "libraries\$library.metadata.toml"
    if (-not (Test-Path -LiteralPath $metadata)) {
        continue
    }

    $metadataText = Get-Content -LiteralPath $metadata -Raw
    $dependencyLine = [regex]::Match(
        $metadataText,
        '(?m)^\s*dependencies\s*=\s*\[(?<items>[^\]]*)\]\s*$'
    )
    if (-not $dependencyLine.Success) {
        continue
    }

    $dependencies = @()
    foreach ($match in [regex]::Matches($dependencyLine.Groups['items'].Value, '"(?<name>[^"]+)"')) {
        $dependency = $match.Groups['name'].Value
        if (-not $librarySources.ContainsKey($dependency)) {
            throw "Library '$library' depends on missing library '$dependency'."
        }
        if ($dependency -eq $library) {
            throw "Library '$library' cannot depend on itself."
        }
        if ($dependencies -notcontains $dependency) {
            $dependencies += $dependency
        }
    }
    $libraryDependencies[$library] = $dependencies
}

# The compiler resolves modules only from the staging host, so every dependency
# must be compiled and copied there before its dependent module is built.
$buildOrder = [System.Collections.Generic.List[string]]::new()
$buildStates = @{}
$buildStack = [System.Collections.Generic.List[string]]::new()
function Resolve-LibraryBuildOrder([string]$library) {
    $state = $buildStates[$library]
    if ($state -eq "done") {
        return
    }
    if ($state -eq "visiting") {
        $cycle = @($buildStack + $library) -join " -> "
        throw "Library dependency cycle: $cycle"
    }

    $buildStates[$library] = "visiting"
    $buildStack.Add($library)
    foreach ($dependency in $libraryDependencies[$library]) {
        Resolve-LibraryBuildOrder $dependency
    }
    $null = $buildStack.RemoveAt($buildStack.Count - 1)
    $buildStates[$library] = "done"
    $buildOrder.Add($library)
}

if ($RequestedLibrary.Count -gt 0) {
    $buildRoots = @($RequestedLibrary | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    foreach ($library in $buildRoots) {
        if (-not $librarySources.ContainsKey($library)) {
            throw "Requested library source is missing: $library"
        }
    }
} else {
    $buildRoots = @($librarySources.Keys)
}

foreach ($library in ($buildRoots | Sort-Object -Unique)) {
    Resolve-LibraryBuildOrder $library
}

    foreach ($library in $buildOrder) {
        $source = Join-Path $root "libraries\$library.apl"
        $artifact = Join-Path $OutputDirectory "$library.aplmod"
        & $cli build-lib $source $artifact
        if ($LASTEXITCODE -ne 0) {
            throw "Failed to compile library '$library'."
        }
        Copy-Item -LiteralPath $artifact -Destination $compilerLibraries -Force
        $metadata = Join-Path $root "libraries\$library.metadata.toml"
        if (Test-Path -LiteralPath $metadata) {
            $metadataOutput = Join-Path $OutputDirectory "$library.metadata.toml"
            if ([System.IO.Path]::GetFullPath($metadata) -ne [System.IO.Path]::GetFullPath($metadataOutput)) {
                Copy-Item -LiteralPath $metadata -Destination $metadataOutput -Force
            }
            Copy-Item -LiteralPath $metadata -Destination $compilerLibraries -Force
        }
        Write-Host "APL library: $artifact"
    }
} finally {
    if ($cleanupCompilerDirectory -and (Test-Path -LiteralPath $CompilerDirectory)) {
        Remove-Item -LiteralPath $CompilerDirectory -Recurse -Force -ErrorAction SilentlyContinue
    }
}
