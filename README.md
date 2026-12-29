# Absolute Programming Language

Absolute Programming Language (APL) is a language we are building because
existing languages work well alone and become difficult when they have to work
together.

It is not as safe as Rust. It is not as easy as Python. It is not as close to
the machine as C.

The goal is to cover enough of all three areas that many programs no longer
need all three languages.

APL is not related to the array language created by Kenneth E. Iverson. The
name means something different here: not perfect at everything, but complete
enough that a task does not force the program into another language.

> Good enough across the whole stack. Explicit where the stack has boundaries.

![APL Studio running APL code](tests/manual/studio-rich-editor.png)

APL is unfinished. The compiler is bootstrapped, but parts of the native
toolchain still use Rust. Windows programs and native executables work today.
Linux has a working x86_64 CLI/ELF slice and portable ABS package. The Linux
system-facing slice now covers filesystem, process, path, host information,
raw memory, TCP/TLS/UDP, and shared-library imports; AppImage remains a packaging
layer rather than a CPU target. Some diagnostics are still rough. The language
will change.

We keep building it because the entire stack is ours. The parser, checker,
linker, runtime, libraries, native ABI, and development tools can change
together. Their contracts do not have to remain hidden inside wrappers written
for someone else's language.

## A Native Window, For Example

This program creates a Win32 window through `winABS`, the APL wrapper over the
lower-level `windows` module:

```apl
include >> winABS

AVInt std::main() {
  if winABS::available() != true {
    return(ERR=["This example requires Windows"][1])
  }

  WindowConfig config = WindowConfig()
  config.title = "Made with APL"
  config.width = 960
  config.height = 640
  config.minimum_width = 480
  config.minimum_height = 320

  VTime window = config.create()
  if window <= 0 {
    return(ERR=["Could not create the window"][2])
  }

  winABS::show(window)
  return std::windows_run_message_loop()
}
```

The equivalent raw Win32 C program needs a registered window class, a window
procedure, instance and handle management, `CreateWindowExW`, a message loop,
and cleanup. Even a small version commonly takes around 80 lines.

A C library could hide the same boilerplate. That is not the point.

`WindowConfig` keeps the ordinary Win32 defaults in one editable object. The
program sets the fields it needs, checks the returned window handle, and then
runs the message loop. Programs that need lower-level calls can use `windows`
directly.

## A Game On The Same Stack

![The APL platformer running on Windows](examples/platformer.png)

This is the [platformer source](examples/platformer_gui.apl). It creates a
native window through `winABS` and handles keyboard, timer, and paint events in
APL. Arrow keys move the player, Space jumps, P pauses, and Enter restarts.

The level's platforms, hazards, and coins are APL lists. A 16 ms timer advances
movement, gravity, collisions, and the camera; another timer updates the clock.
On `WM_PAINT`, the program turns world positions into screen positions, builds
a list of colored rectangles, and draws them in one backbuffer batch. Score,
lives, and the goal are also handled in APL. There is a playable
[Snake example](examples/snake_gui.apl) built on the same library.

From the `examples` directory, build the platformer with
`abs build platformer_gui.apl as exe`. The executable is written to
`examples/dist/platformer_gui.exe`.

## One Program, Not A Stack Of Languages

A real program rarely uses one language.

Python handles application logic. C++ provides a native library. Rust runs a
service. A build system connects them. Each part may work correctly on its own,
while the complete program remains fragile.

A Python integer silently crossing into a C++ `long long` may be harmless for
years and then fail on one unexpected value. Every boundary adds another place
where the program can be locally correct and globally wrong.

APL tries to remove as many of these boundaries as possible.

It should be possible to parse text without writing C-style buffer code and
then call Win32 without moving the application into C++. A program should use
high-level lists where they are convenient and explicit memory where direct
control is required. The same source should run through the portable runtime
and compile into a native executable.

This does not make every operation equally high-level.

Calling an operating-system API still requires an explicit contract. Manual
memory still requires ownership rules. Foreign functions still have an ABI.
APL does not hide these boundaries. It tries to keep them inside one checked
program instead of spreading them across several languages.

APL aims to be:

- simple enough for small scripts;
- structured enough for large applications;
- fast enough for native programs;
- low-level enough for systems work;
- strict enough to check the contracts between these layers.

It does not need to win every benchmark. It needs to stop one weak boundary
from breaking the whole program.

## What Works Today

APL currently has:

- an APL-written lexer, parser, semantic checker, IR, linker, verifier, VM,
  artifact layer, and bootstrap driver;
- portable execution and native Windows executable builds from the same
  checked source;
- explicit AV, ASV, and SASV protection levels;
- functions, lists, dictionaries, slicing, bounded loops, non-fallthrough
  `match`, classes, inheritance, copied C-like structures, and explicit
  whole-program errors;
- named `.aplmod` libraries with metadata, dependencies, namespaces,
  `include`, `exclude`, `using namespace`, and conflict-checked `nc`;
- tracked raw memory with stable identities, bounds and permission checks,
  owned and borrowed addresses, indirect calls, and explicit reclamation;
- a Windows library with DLL calls, windows, controls, RichEdit operations,
  dialogs, menus, resources, processes, timers, callbacks, and decoded events;
- a Win32 Studio with syntax highlighting, line numbers, F5 portable run, F7
  native build, and a source debugger.

The standard library currently includes math, console, bit operations,
datetime, random, timers, cryptography, classes, raw memory, filesystem,
process, `sys`, `path`, and Windows.

See [the implementation status](docs/status.md) for the exact boundary. That
document is intentionally more precise and less friendly than this README.

## What Does Not Work Yet

- Native builds still use Cargo and the Rust runtime bridge for the final link.
- The native backend still represents many values through a dynamic ABI. It is
  not yet the final direct machine-code backend.
- Linux has an x86_64 ELF/native path with console, filesystem, raw memory,
  TCP, TLS, UDP, process, path/sys, shared-library imports, and ABS project-tool
  support. AppImage output now uses an external `appimagetool` runtime; the
  Linux acceptance suite already covers these runtime contracts.
- WASM, Kolibri, and AArch64 code-generation targets are not enabled yet; the
  next target work starts from the tested Linux ELF ABI.
- Badian now provides the package registry contract, stable package IDs,
  dependency records, lockfile checksums, archive selection, and an explicit
  `in dir` install store. The registry itself is a small static APD repository;
  version solving remains intentionally minimal while the format settles.
- Synchronous callbacks from arbitrary native code into APL functions are not
  implemented.
- Some host and portable diagnostics disagree about source positions.
- The installer is not code-signed.
- APL Studio is still written in Rust. Rewriting it in APL is a future
  acceptance test for the Windows, filesystem, path, and system libraries.

These are project limits, not hidden footnotes. Current regressions are kept as
small programs under `tests/regressions/open/`.

## Trying It

The complete Studio experience currently targets 64-bit Windows. The CLI and
ABS project tool also have a tested x86_64 Linux package. You need a current
Rust toolchain while the final native linker still uses Cargo.

Build a complete portable package with the CLI, Studio, compiler sources,
standard libraries, examples, and documentation:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_release.ps1
.\dist\package\apl_studio.exe
```

The package also includes `abs`, a project tool written in APL. For example:

```powershell
.\dist\package\abs.cmd new hello
cd hello
..\dist\package\abs.cmd check
..\dist\package\abs.cmd build
```

Run `abs help` for the command list on Linux (or `abs.cmd` on Windows). The [ABS guide](docs/abs.md) covers
project and library layouts, build formats, and current limits.

Package distribution is handled by the standalone [Badian package manager](https://github.com/artstrnv-code/badian).
Use `badian install` for dependencies and `badian publish from <repository-url>`
for a package archive; the [static registry](https://github.com/artstrnv-code/apl-registry)
stores immutable releases and checksums.

For a smaller compiler-only start:

```powershell
cargo build -p apl
.\target\debug\apl.exe check .\examples\package_smoke.apl
.\target\debug\apl.exe run .\examples\package_smoke.apl
```

Build a native executable from the command line:

```powershell
.\dist\package\apl.exe compile-native .\examples\windows_window.apl
```

Studio uses `F5` for portable execution, `F6` for debugging, and `F7` to save a
native Windows executable. Native executables do not need Studio or `.aplmod`
files at runtime.

The installer and portable archive process is described in
[the installation guide](docs/installation.md).

## How The Compiler Fits Together

The current path is deliberately mixed while APL bootstraps itself:

```text
APL source
    -> APL-written frontend and semantic checker
    -> linked APL artifact
    -> portable VM or native lowering
    -> executable
```

Rust still provides the host process, several audited system boundaries, and
the final native link. New compiler logic belongs in `std/*.apl` when the
language can express it. Operating-system primitives stay behind small host
contracts until APL can own those layers itself.

This is already more self-hosted than a source-to-C frontend. The native
toolchain has a closed bootstrap path: the seed generation is created by the
Rust host once, then `build-native-toolchain-selfhost` feeds the driver source
back through that native APL compiler. The release-profile acceptance gate is
intentionally expensive while the large driver is being optimized. Rust still
performs the final package/link step, and the low-level runtime remains a small
Rust crate; those boundaries are explicit rather than hidden behind the word
"self-hosted".

Bootstrap a second native toolchain generation:

```powershell
apl build-native-toolchain build\native_toolchain
cargo build --manifest-path build\native_toolchain\Cargo.toml

$seed = "build\native_toolchain\target\debug\apl_native_toolchain_compiled_native.exe"
apl build-native-toolchain-selfhost $seed `
  build\native_toolchain\source\native_toolchain.apl `
  build\native_toolchain_selfhost
cargo build --manifest-path build\native_toolchain_selfhost\Cargo.toml
```

The seed executable performs parsing, checking, linking, native lowering, ABI
lowering, and assembly emission for its own driver. The generated package keeps
`source/native_toolchain.apl` so the next bootstrap step is reproducible.

## Repository Map

- `std/` contains the APL-written compiler and VM.
- `libraries/` contains canonical standard-library sources.
- `crates/` contains the Rust host, runtimes, system boundaries, CLI, and the
  current Studio.
- `examples/` contains small programs meant to be read and run.
- `tests/` contains language, bootstrap, regression, and manual UI tests.
- `docs/` separates implemented behavior from future design.
- `tools/` and `installer/` build the portable package and Windows installer.

Generated data lives under `build/`, `target/`, and `dist/`. It is not source.

## Documentation

- [Getting started](docs/getting-started.md)
- [Russian user manual](docs/manual/README.md)
- [Language reference](docs/language.md)
- [Current implementation status](docs/status.md)
- [Compiler architecture](docs/architecture.md)
- [Compiler diagnostics](docs/diagnostics.md)
- [APL Studio](docs/studio.md)
- [Windows library contract](docs/windows.md)
- [Tracked raw memory](docs/raw-memory.md)
- [Installation and distribution](docs/installation.md)
- [ABS project tool](docs/abs.md)
- [Roadmap and accepted future design](docs/roadmap.md)

`APL_CONTEXT.md` is the short development handoff. Historical journals remain
under `docs/history/`; they are not the current specification.

## Project resources

Native projects can describe their identity, target, icon, and embedded assets
in [`proj.meta.toml`](docs/project_metadata.md).  Add `include >> resource` and
read assets by logical name; the same source works in `apl run` and in a native
binary.

## License

APL is available under the [MIT License](LICENSE).
