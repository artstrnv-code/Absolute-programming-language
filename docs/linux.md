# Linux target

APL can now lower native code for `x86_64-unknown-linux-gnu` using the Linux
SysV ABI and ELF assembly format. The first target is deliberately small: it
uses the normal native runtime for console, filesystem, TCP, and core values;
Windows resources and Windows GUI calls are not part of this target.

Generate a Linux native package from Windows:

```powershell
apl build-native .\examples\linux_hello.apl .\build\linux-hello x86_64-unknown-linux-gnu
```

Build that generated package on Ubuntu with a Linux Rust/Cargo toolchain, then
run the resulting ELF directly:

```bash
chmod +x target/x86_64-unknown-linux-gnu/release/linux_hello_compiled_native
./target/x86_64-unknown-linux-gnu/release/linux_hello_compiled_native
```

To build the APL command-line compiler itself on Linux, run from the checkout:

```bash
./tools/build_linux.sh
target/x86_64-unknown-linux-gnu/release/apl --check examples/linux_hello.apl
```

The reproducible Linux acceptance gate is:

```bash
./tools/test_linux.sh
```

It runs all CLI integration tests against the ELF target and, when a Linux
package already exists, checks `abs hello` and `apl --check`. Set
`APL_LINUX_REBUILD_PACKAGE=1` to rebuild `dist/APL-linux-x64` before the smoke
check.

`APL_LINUX_PROFILE=debug ./tools/build_linux.sh` selects a debug build. The
script deliberately builds the CLI only: APL Studio is Win32-only. A Linux
ABS package can be made by compiling `tools/abs/abs.apl` with
`compile-auto-release`, then placing the resulting `abs_compiled_native` next
to `tools/abs/abs` as `abs_core` and placing this Linux CLI beside it as
`apl`. `abs.sh` remains a compatibility alias.

The repository automates that layout as well:

```bash
./tools/build_linux_package.sh
cd dist/APL-linux-x64
./abs hello
```

The package builder also places the shipped `.aplmod`, metadata, and APL source
files in `libraries/`. The source copy is used by host-runtime features such as
secret red zones, while artifacts handle ordinary linked programs. Transitive
standard-library imports (for example the `path` dependency on `sys` and
`console`) therefore resolve without a checkout.

Win32-only `windows` and `winABS` modules are deliberately omitted from this
archive. They remain part of the Windows package and are not linked into Linux
ELF programs.

The Linux runtime provides tracked allocation and reallocation through
`memory::malloc`/`memory::realloc`, plain TCP through `net::connect`, certificate-
verified TLS through `net::tls_connect`, UDP through `net::udp_bind`,
`net::udp_send_to`, and `net::udp_receive_from`, synchronous child processes through
`proc::run`, and portable directory/file operations through `fs::mkdir`,
`fs::list`, `fs::is_dir`, `fs::size`, `fs::canonicalize`, `fs::rename`,
`fs::copy`, and `fs::remove_all`. `fs::remove` remains the single-file
operation. `sys` exposes
host identity, process ID, hostname, executable path, temporary directory, and
environment information, while
`path` provides separator-aware path manipulation. Linux TLS uses Rustls with
bundled `webpki-roots`, so an OpenSSL installation is not required for an APL
binary.

Typed foreign imports also work for ELF shared libraries. For example,
`include >> "libc.so.6"` plus `DLLfunc Int libc::getpid()` uses `dlopen`,
`dlsym`, the tracked raw-memory capability table, and the SysV64 ABI.
`abs build <file> as appimage` stages an AppDir and delegates the final runtime
embedding to `appimagetool` (or the executable named by `APPIMAGETOOL`).  A
`build.icon` PNG or SVG is copied beside the desktop entry using the project
name; ICO remains a Windows-only icon format.  AppImage is a distribution
container around an ELF executable, not a separate CPU target; the tool is
therefore an optional packaging dependency rather than part of the APL runtime.
