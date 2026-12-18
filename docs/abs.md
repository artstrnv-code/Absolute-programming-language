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
| `abs check [file]` | Checks an executable source without building it. |
| `abs check [file] as library` | Checks a library by building a temporary module and removing it. |
| `abs build [file]` | Builds an optimized executable or uses the project kind from `abs.toml`. |
| `abs build [file] as library` | Builds a `.aplmod` module and copies its metadata. |
| `abs run [file]` | Builds and runs a native executable. |
| `abs help` | Prints the command list. |

Run `check`, `build`, or `run` inside a generated project directory to use its
`entry` setting. A file argument overrides that setting. The generated
`abs.toml` has a `[project]` section with `name`, `entry`, and `kind`; `kind`
is `exe` or `library`. ABS currently reads the simple string assignments it
generates, not arbitrary TOML expressions. Build results go to `dist/`; native
intermediate files go to `build/`. Both directories are ignored by Git.

`abs build main.apl as exe` explicitly selects the executable format. The
executable is compiled with Cargo's release profile. `abs run` uses the debug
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
../abs build
./dist/hello
```

Linux `abs build` produces an ELF executable without the `.exe` suffix. The
`appimage` name is reserved, but still returns an unavailable-backend error
until AppImage packaging is implemented. Native builds invoke the Rust/Cargo
linker through `apl` on both hosts, so building and running require a local
Rust toolchain. Project creation and checks do not need Cargo, except that
library checks use the APL library builder.
