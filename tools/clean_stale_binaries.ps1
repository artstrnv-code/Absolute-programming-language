param(
    [string]$Root
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
}
$Root = [System.IO.Path]::GetFullPath($Root)

$binaryNames = @("apl.exe", "apl_studio.exe", "abs_core.exe")
$scanRoots = @(
    (Join-Path $Root "build"),
    (Join-Path $Root "target"),
    (Join-Path $Root ".verification-target")
)

# Old release snapshots live below dist, but the portable package is the one
# canonical user-facing location and must never be touched by this cleanup.
$dist = Join-Path $Root "dist"
if (Test-Path -LiteralPath $dist) {
    Get-ChildItem -LiteralPath $dist -Directory -Force |
        Where-Object { $_.Name -ne "package" } |
        ForEach-Object { $scanRoots += $_.FullName }
}

$canonical = [System.IO.Path]::GetFullPath((Join-Path $Root "dist\package"))
$removed = 0
$skipped = 0
foreach ($scanRoot in $scanRoots) {
    if (-not (Test-Path -LiteralPath $scanRoot -PathType Container)) {
        continue
    }
    Get-ChildItem -LiteralPath $scanRoot -Recurse -File -Force |
        Where-Object { $binaryNames -contains $_.Name } |
        ForEach-Object {
            $path = [System.IO.Path]::GetFullPath($_.FullName)
            if ($path.StartsWith($canonical + [System.IO.Path]::DirectorySeparatorChar,
                    [System.StringComparison]::OrdinalIgnoreCase)) {
                return
            }
            try {
                Remove-Item -LiteralPath $path -Force -ErrorAction Stop
                $removed += 1
            } catch {
                # A debugger, antivirus, or another short-lived build process
                # can hold a non-canonical artifact open.  It must not prevent
                # creation of the new package; keep the warning explicit so a
                # developer can remove the file after releasing the handle.
                $skipped += 1
                Write-Warning "Could not remove stale binary '$path': $($_.Exception.Message)"
            }
        }
}

Write-Host "Removed stale APL binaries: $removed; skipped locked binaries: $skipped"
