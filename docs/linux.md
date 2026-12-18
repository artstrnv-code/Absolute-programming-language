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

The package builder also places the shipped `.aplmod` and metadata files in
`libraries/`, so transitive standard-library imports (for example the `path`
dependency on `sys` and `console`) resolve without a checkout.

The Linux runtime provides plain TCP through `net::connect`, certificate-
verified TLS through `net::tls_connect`, synchronous child processes through
`proc::run`, and portable directory/file operations through `fs::mkdir` and
`fs::copy`. `sys` exposes host identity and environment information, while
`path` provides separator-aware path manipulation. Linux TLS uses Rustls with
bundled `webpki-roots`, so an OpenSSL installation is not required for an APL
binary.
AppImage packaging comes after this ELF path is stable; AppImage is a
distribution container around an ELF executable, not a separate CPU target.
