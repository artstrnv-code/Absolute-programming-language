param(
    [string]$Cli = "",
    [string]$CompareCli = "",
    [string]$Manifest = "tests/corpus.json"
)

$ErrorActionPreference = "Stop"

$root = [System.IO.Path]::GetFullPath(
    (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path))
)

if ([string]::IsNullOrWhiteSpace($Cli)) {
    $candidates = @(
        (Join-Path $root "target\debug\apl.exe"),
        (Join-Path $root "dist\package\apl.exe")
    )
    $Cli = $candidates | Where-Object {
        Test-Path -LiteralPath $_ -PathType Leaf
    } | Select-Object -First 1
}
if ([string]::IsNullOrWhiteSpace($Cli)) {
    throw "APL CLI was not found. Build it first or pass -Cli <path>."
}
if (-not [System.IO.Path]::IsPathRooted($Cli)) {
    $Cli = Join-Path (Get-Location) $Cli
}
$Cli = [System.IO.Path]::GetFullPath($Cli)
if (-not (Test-Path -LiteralPath $Cli -PathType Leaf)) {
    throw "APL CLI was not found: $Cli"
}

if (-not [string]::IsNullOrWhiteSpace($CompareCli)) {
    if (-not [System.IO.Path]::IsPathRooted($CompareCli)) {
        $CompareCli = Join-Path (Get-Location) $CompareCli
    }
    $CompareCli = [System.IO.Path]::GetFullPath($CompareCli)
    if (-not (Test-Path -LiteralPath $CompareCli -PathType Leaf)) {
        throw "Comparison APL CLI was not found: $CompareCli"
    }
    if ([string]::Equals($Cli, $CompareCli, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "-CompareCli must point to a different executable than -Cli."
    }
}

if (-not [System.IO.Path]::IsPathRooted($Manifest)) {
    $Manifest = Join-Path $root $Manifest
}
$Manifest = [System.IO.Path]::GetFullPath($Manifest)
if (-not (Test-Path -LiteralPath $Manifest -PathType Leaf)) {
    throw "Corpus manifest was not found: $Manifest"
}

$corpus = Get-Content -LiteralPath $Manifest -Raw -Encoding UTF8 | ConvertFrom-Json
if ($corpus.format -ne 1) {
    throw "Unsupported corpus manifest format '$($corpus.format)'."
}
if ($null -eq $corpus.cases -or $corpus.cases.Count -eq 0) {
    throw "Corpus manifest contains no cases."
}

function Resolve-CasePath([string]$relativePath) {
    if ([System.IO.Path]::IsPathRooted($relativePath)) {
        return [System.IO.Path]::GetFullPath($relativePath)
    }
    return [System.IO.Path]::GetFullPath((Join-Path $root $relativePath))
}

function Read-OptionalString($case, [string]$property) {
    $value = $case.$property
    if ($null -eq $value) {
        return $null
    }
    return [string]$value
}

$temporaryRoot = Join-Path ([System.IO.Path]::GetTempPath()) (
    "apl-corpus-" + [guid]::NewGuid().ToString("N")
)
New-Item -ItemType Directory -Path $temporaryRoot -Force | Out-Null

$passed = 0
$failed = 0
try {
    foreach ($case in @($corpus.cases)) {
        $name = Read-OptionalString $case "name"
        $relativeSource = Read-OptionalString $case "path"
        $mode = Read-OptionalString $case "mode"
        if ([string]::IsNullOrWhiteSpace($name) -or
            [string]::IsNullOrWhiteSpace($relativeSource) -or
            ($mode -ne "check" -and $mode -ne "run")) {
            throw "Every corpus case needs name, path, and mode=check|run."
        }

        $source = Resolve-CasePath $relativeSource
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            throw "Corpus case '$name' points to missing source '$relativeSource'."
        }

        $stdoutFile = Join-Path $temporaryRoot ([guid]::NewGuid().ToString("N") + ".out")
        $stderrFile = Join-Path $temporaryRoot ([guid]::NewGuid().ToString("N") + ".err")
        $arguments = @($mode, $source)
        if ($null -ne $case.args) {
            $arguments += @($case.args | ForEach-Object { [string]$_ })
        }

        # APL chooses the native interactive path when stdin is a terminal.
        # The corpus is a non-interactive portable gate, so send one empty
        # submission and close stdin explicitly even when this script itself
        # is launched from an interactive PowerShell window.
        "" | & $Cli @arguments 1> $stdoutFile 2> $stderrFile
        $exitCode = $LASTEXITCODE
        $stdout = if (Test-Path -LiteralPath $stdoutFile) {
            Get-Content -LiteralPath $stdoutFile -Raw -Encoding UTF8
        } else {
            ""
        }
        $stderr = if (Test-Path -LiteralPath $stderrFile) {
            Get-Content -LiteralPath $stderrFile -Raw -Encoding UTF8
        } else {
            ""
        }
        if ($null -eq $stdout) {
            $stdout = ""
        }
        if ($null -eq $stderr) {
            $stderr = ""
        }

        $expectedExit = if ($null -eq $case.expected_exit) { 0 } else {
            [int]$case.expected_exit
        }
        $problems = @()
        if ($exitCode -ne $expectedExit) {
            $problems += "exit $exitCode, expected $expectedExit"
        }
        $expectedStdout = Read-OptionalString $case "expected_stdout"
        if ($null -ne $expectedStdout -and $stdout -cne $expectedStdout) {
            $problems += "stdout mismatch (expected '$expectedStdout', got '$stdout')"
        }
        foreach ($needle in @($case.stderr_contains)) {
            if (-not $stderr.Contains([string]$needle)) {
                $problems += "stderr does not contain '$needle'"
            }
        }

        if (-not [string]::IsNullOrWhiteSpace($CompareCli)) {
            $compareStdoutFile = Join-Path $temporaryRoot ([guid]::NewGuid().ToString("N") + ".compare.out")
            $compareStderrFile = Join-Path $temporaryRoot ([guid]::NewGuid().ToString("N") + ".compare.err")
            "" | & $CompareCli @arguments 1> $compareStdoutFile 2> $compareStderrFile
            $compareExitCode = $LASTEXITCODE
            $compareStdout = if (Test-Path -LiteralPath $compareStdoutFile) {
                Get-Content -LiteralPath $compareStdoutFile -Raw -Encoding UTF8
            } else {
                ""
            }
            if ($null -eq $compareStdout) {
                $compareStdout = ""
            }
            if ($compareExitCode -ne $expectedExit) {
                $problems += "comparison exit $compareExitCode, expected $expectedExit"
            }
            if ($null -ne $expectedStdout -and $compareStdout -cne $expectedStdout) {
                $problems += "comparison stdout mismatch (expected '$expectedStdout', got '$compareStdout')"
            }
            if ($compareExitCode -ne $exitCode) {
                $problems += "CLI exit mismatch ($exitCode vs $compareExitCode)"
            }
            if ($compareStdout -cne $stdout) {
                $problems += "CLI stdout mismatch"
            }
        }

        if ($problems.Count -eq 0) {
            $passed += 1
            Write-Host ("PASS {0}" -f $name)
        } else {
            $failed += 1
            Write-Host ("FAIL {0}: {1}" -f $name, ($problems -join "; "))
        }
    }
} finally {
    if (Test-Path -LiteralPath $temporaryRoot) {
        Remove-Item -LiteralPath $temporaryRoot -Recurse -Force
    }
}

Write-Host ("Corpus: {0} passed, {1} failed." -f $passed, $failed)
if ($failed -ne 0) {
    exit 1
}
