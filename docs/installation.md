# Installation And Distribution

APL currently targets 64-bit Windows for its complete Studio and installer
experience. The portable compiler layers also run on supported Rust hosts.

## Windows Installer

The installer places these components under the current user's local Programs
directory and does not require administrator rights:

- `apl.exe` command-line compiler and runner;
- `apl_studio.exe` Win32 editor, runner, debugger, and native build shell;
- `abs.cmd` and its APL-compiled core for project creation, checks, and builds;
- the APL-written compiler sources used to build the embedded toolchain;
- the native runtime crate used by the current F7 bootstrap linker path;
- its vendored `apl_raw_memory`, `apl_crypto`, and `apl_windows` system-boundary
  crates, so native builds resolve the same capabilities as F5;
- compiled standard `.aplmod` libraries and their APL sources;
- examples, focused documentation, and the MIT license;
- Start menu shortcuts and an `.apl` Open With registration;
- a user `PATH` entry for the CLI, selected by default and optional during
  installation.

The uninstaller removes the registered file type, shortcuts, installed files,
and only the exact PATH entry it added.

Open a new terminal after installation. `apl` can then be called from any
directory, for example:

```powershell
apl --check D:\projects\hello.apl
apl run D:\projects\hello.apl
```

When `apl run` is started from a terminal, it uses the native backend to read
input interactively and display output as the program runs. The first run may
take longer while the native executable is built; subsequent runs reuse its
build cache. Redirected input continues to use the portable runner and the
provided lines.

The installed tree carries `apl-distribution.toml`. Tools and future package
management code must use that manifest instead of guessing repository paths.
The console module is stored as `console.aplmod` and exports `con::`; `con` is
a reserved Windows device filename and cannot be a portable package identity.

## Portable Package

Build the binaries, modules, documentation bundle, ZIP archive, and checksum:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_release.ps1
```

The script builds through the ignored `build/release-target/` Cargo directory,
not `target/release/`, so an open developer copy cannot lock the release
binary. Standard modules are rebuilt into an isolated compiler library
directory, and native runtime dependencies are vendored offline from its
checked-in standalone lockfile. CI and verification jobs may isolate all
output without touching the canonical package:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_release.ps1 `
  -DistDirectory "$env:TEMP\apl-release" `
  -CargoTargetDirectory "$env:TEMP\apl-release-target"
```

The shipped standard modules are listed in `libraries/release.txt`. Incomplete
experimental sources stay in the repository until they pass `build-lib` and
are added to that list.

Results are written under `dist/`:

- `package/` - unpacked installer payload;
- `APL-<version>-windows-x64.zip` - portable archive;
- `APL-<version>-windows-x64.zip.sha256` - checksum;
- `package/apl_studio.exe` - the single canonical Studio binary, already beside
  its CLI, compiler components, and libraries.
- `package/abs.cmd` - the project command; keep it beside `abs_core.exe` and
  `apl.exe` when copying the portable package.

Build caches are not additional APL installations. Before a release build,
`tools/clean_stale_binaries.ps1` removes old `apl.exe`, `apl_studio.exe`, and
`abs_core.exe` copies from `build/`, `target/`, verification output, and old
release snapshots. The only user-facing binaries are the three files in
`dist/package`.

Before an archive is created, the release script validates the distribution
manifest, compiler/runtime payload, source/artifact pairs, and packaged CLI.
The same verifier can exercise the complete offline native path explicitly:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\verify_package.ps1 `
  -PackageDirectory .\dist\package -NativeSmoke
```

## Installer Build

Install Inno Setup 6, then run:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_installer.ps1
```

The installer is emitted to `dist/installer/`. The recipe is maintained in
`installer/windows/apl.iss`. Release executables are not code-signed yet, so
Windows may show an unknown-publisher warning. Even with `-SkipRelease`, the
installer script refuses to consume a payload that fails package verification.

## Library Resolution

For `include >> name`, APL searches in this order:

1. `<source directory>/libraries/name.aplmod`;
2. `<apl.exe or apl_studio.exe directory>/libraries/name.aplmod`;
3. for developer binaries inside this repository only,
   `<workspace>/build/libraries/name.aplmod`;
4. the legacy ignored `<workspace>/libraries/name.aplmod` location.

This keeps a project's pinned local module authoritative while allowing the
installer to provide standard libraries globally. Workspace builds prefer the
dedicated generated directory, so an old source-adjacent artifact cannot mask
a module rebuilt by `tools/build_libraries.ps1`.

## Native Build Requirement

Studio F7 now resolves its native runtime and vendored Rust dependencies from
`compiler/native-runtime` beside the installed tools, so it needs neither an
APL source checkout nor network access. It still invokes the external
Rust/Cargo toolchain for the final native link. F5 execution, checking,
portable artifacts, editing, and debugging do not require Cargo.

Generated native packages contain a local Cargo source configuration. Build
one manually from inside its directory so Cargo discovers that configuration;
Studio and `compile-native` set this working directory automatically.

A source-specific Windows icon can be declared beside `program.apl` in
`program.build.toml`:

```toml
format = 1

[windows]
icon = "assets/program.ico"
```

The native package embeds the icon during the final link. The path is resolved
relative to the source file, and an absent or invalid icon fails the build.

Removing the final Cargo requirement depends on native object emission and a
platform linker; it is a compiler milestone, not an installer workaround.

## Rebuilding the native toolchain with APL

The first native toolchain is the seed generation. It stores the exact APL
driver source beside its package, so a later generation can compile that
driver through APL itself:

```powershell
apl build-native-toolchain build\native_toolchain
cargo build --manifest-path build\native_toolchain\Cargo.toml
$seed = "build\native_toolchain\target\debug\apl_native_toolchain_compiled_native.exe"
apl build-native-toolchain-selfhost $seed `
  build\native_toolchain\source\native_toolchain.apl `
  build\native_toolchain_selfhost
```

The second command uses the seed's `APLNREQ1` protocol for all compiler passes.
Cargo is still used to package and link the returned assembly, but no Rust
frontend or semantic compiler runs during that self-host step.

## Badian Package Store

The installer-owned `libraries/` directory is read-only application content.
The standalone Badian package manager uses a project-local `.badian/packages`
store by default. `badian install ... in dir <path>` selects a machine-wide or
shared store (for example `D:\apl-packages`). Badian reads
explicit `badian.toml` metadata, stable package IDs, lockfile checksums, and
the static APD registry. Publish only from a checkout whose `origin` matches
the explicit repository argument:

```text
badian publish from https://github.com/author/package
```

ZIP is the default archive format. A package may select `tar.gz`, `tar.xz`, or
`tar.bz2`; versions use `MAJOR.MINOR.PATCH` with an optional prerelease tag,
such as `0.1.0-beta`. See the [Badian README](https://github.com/artstrnv-code/badian)
for the complete command and manifest contract.
