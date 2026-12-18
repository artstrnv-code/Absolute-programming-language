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

The minimal Linux runtime intentionally reports an explicit error for
`net::tls_connect` until a Linux TLS provider is selected. Plain TCP through
`net::connect` is available. AppImage packaging comes after this ELF path is
stable; AppImage is a distribution container around an ELF executable, not a
separate CPU target.
