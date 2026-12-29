# ABS Project Tool

`abs` is the APL-written command tool for small APL projects. The Windows
package supplies `abs.cmd`, `abs_core.exe`, and `apl.exe` in one directory.
The Linux package supplies an executable `abs`, its compiled `abs_core`,
and the compatibility alias `abs.sh`,
and the Linux `apl` compiler beside it. The launchers pass fixed input slots
to the same APL implementation in `tools/abs/abs.apl`.

Run `abs.cmd` from the package directory or add that directory to `PATH`.

| Command | Result |
| --- | --- |
| `abs hello` | Prints `world` to test the installation. |
| `abs version` | Prints ABS and APL compiler versions. |
| `abs new hello` | Creates an executable project in `hello/`. |
| `abs create math/core` | Creates a library project in `math/`, with `core.apl` and `math.metadata.toml`. |
| `abs check [file] as <format>, <options>` | Checks a source without building it. |
| `abs check [file] as library` | Checks a library by building a temporary module and removing it. |
| `abs build [file] as exe, <options>` | Builds a Windows executable; valid on Windows only. |
| `abs build [file] as elf, <options>` | Builds an ELF executable; valid on Linux only. |
| `abs build [file]` | Uses the platform kind from `proj.meta.toml`. |
| `abs build [file] as library` | Builds a `.aplmod` module and copies its metadata. |
| `abs run [file]` | Builds and runs a native executable. |
| `abs clean` | Removes only the generated `build/` and `dist/` directories. |
| `abs help` | Prints the command list. |

Run `check`, `build`, or `run` inside a generated project directory to use its
`entry` setting. A file argument overrides that setting. New projects use
`proj.meta.toml` with `[project]` identity and `[build]` output settings;
`kind` is `exe` on Windows, `elf` on Linux, or `library`. ABS also accepts the
older `abs.toml` as a compatibility fallback. Native APL builds additionally
read `[resources].embed` and `build.icon` from `proj.meta.toml`; see
`docs/project_metadata.md`. Build results go to `dist/`; native
intermediate files go to `build/`. Both directories are ignored by Git.

`abs build main.apl as exe, release, all warnings, target x86-64` explicitly
selects the Windows executable format and build policy. On Linux use
`abs build main.apl as elf, release, target x86-64` to explicitly select an ELF
executable. Clauses are comma-separated and may be written in any order:
`release`, `debug`, `all warnings`, and `target x86-64`. The executable is
compiled with Cargo's release profile by default. `abs run` uses the debug
profile for quicker repeated runs and leaves the optimized `dist/` executable
intact. ABS now selects the APL host runtime backend for a source containing
`thread` declarations; that backend embeds the train IR in the executable.
Other sources continue through the native compiler. The CLI exposes
`apl compile-auto` and `apl compile-auto-release` for the same selection, and
`apl compile-native-release <file> [output-directory]`; its executable is under
`target/release/` in the generated package.

For repeated native development builds, keep Cargo's cache in a stable
directory instead of compiling the runtime from scratch for every package:

```powershell
$env:CARGO_TARGET_DIR = "D:\veles\.tmp\apl-native-target"
$env:CARGO_BUILD_BUILD_DIR = "D:\veles\.tmp\apl-native-build"
abs build .\examples\hello.apl
```

The CLI respects these standard Cargo variables. Without them, package-local
target directories remain the default for compatibility and portability.

On Linux, the same commands are available through `abs`:

```bash
chmod +x abs abs.sh abs_core apl
./abs hello
./abs new hello
cd hello
../abs check
../abs build as elf
./dist/hello
```

Linux `abs build ... as elf` produces an ELF executable without the `.exe` suffix;
`as exe` is rejected there so the output format is never ambiguous. Windows
uses `as exe`. The
`appimage` form now stages a standard `AppDir` and invokes `appimagetool`; a
`build.icon` declared in `proj.meta.toml` is staged when it is a `.png` or `.svg`.
Set `APPIMAGETOOL` when the executable is not on `PATH`. The resulting file is
`dist/<name>-x86_64.AppImage`. A machine without an AppImage runtime reports a
clear dependency error instead of producing a mislabeled archive. Native builds
invoke the Rust/Cargo linker through `apl` on both hosts, so building and
running require a local Rust toolchain. Project creation and checks do not need
Cargo, except that library checks use the APL library builder.

For a clean Ubuntu host, the official tool can be installed into a user-owned
directory and passed explicitly:

```bash
mkdir -p "$HOME/bin"
curl -L -o "$HOME/bin/appimagetool-x86_64.AppImage" \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$HOME/bin/appimagetool-x86_64.AppImage"
APPIMAGETOOL="$HOME/bin/appimagetool-x86_64.AppImage" \
  ./abs build src/main.apl as appimage
```
