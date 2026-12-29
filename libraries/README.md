# Standard Libraries

This directory is the canonical source location for libraries shipped with
APL. Library code stays in APL wherever the language can express the required
behavior; host runtime primitives are reserved for operating-system boundaries.

Current modules:

- `math.apl` - constants, roots, logarithms, angle conversion, and trigonometry.
- `console.apl` - console formatting, input, and basic case conversion under
  the `con::` namespace. The file is not named `con` because that is a reserved
  Windows device name.
- `bitops.apl` - signed 64-bit bitwise operations and shifts.
- `datetime.apl` - Gregorian calendar calculation; system-clock access is partial.
- `random.apl` - deterministic Park-Miller pseudo-random operations.
- `timer.apl` - monotonic timing over Rust runtime primitives.
- `threads.apl` - the packaged contract for the host-backed virtual-train
  scheduler. The source is intentionally empty: `station`, `thread`, `go`,
  and `threads::...` operations are lowered by the threaded host runtime, so
  an APL wrapper cannot accidentally shadow their scheduler semantics.
- `fs.apl` - public text/byte reads, replacement writes, appends, existence,
  canonical paths, directory creation/listing, directory checks, file sizes, rename, copy, and
  single-file or recursive removal over portable host primitives.
- `resource.apl` - read-only access to logical resources embedded by a native
  build from `proj.meta.toml`; it shares the same contract during `apl run`.
- `data.apl` - runtime readers for typed `.apd` declaration records. Compile-time
  overlays use the `data::read` directive and do not execute APD content.
- `gfx.apl` - target-neutral 2D frame command buffers for rectangles, lines,
  ellipses, clearing, and metadata queries. It returns updated frame values;
  `winABS::paint_gfx_frame` is the first platform adapter.
- `process.apl` - portable synchronous child-process execution through
  `proc::run(program, arguments, input, working_directory)`, returning
  `[exit_code, stdout, stderr]`; it is the process boundary used by the
  cross-platform ABS tool.
- `sys.apl` - current directory, public environment lookup, operating system,
  architecture, CPU count, process ID, hostname, executable path, temporary
  directory, and host path separator.
- `path.apl` - platform-aware path normalization, joining, basename/dirname,
  extension, and stem helpers; it depends on `sys` and `console`.
- `net.apl` - raw byte-networking contract with matching portable and native
  TCP, certificate-verified TLS, and UDP runtime support; higher protocols
  remain separate work.
- `httpA.apl` - minimal text HTTP/1.1 client layered over `net`, including
  strict UTF-8 response decoding, chunked transfer decoding, and HTTPS helpers.
- `wssA.apl` - TLS-backed WebSocket Upgrade/framing layer with masked client
  frames, extended lengths, continuation reassembly, and ping/pong handling.
- `crypto.apl` - SHA-1, SHA-2, and SHA-3 helpers over audited host primitives.
- `classes.apl` - stable instance identities and field storage used by the
  compiler-lowered class surface.
- `raw_memory.apl` - capability-gated tracked allocation and reallocation,
  external address registration, indirect calls, and explicit reclamation
  scopes.
- `windows.apl` - low-level, explicit Win32 DLL declarations and constants:
  Kernel32 process, pipe, timing, thread, and event calls, User32 window/DC
  calls, and GDI backbuffer primitives. It does not hide ABI shapes behind
  host-specific Rust wrappers.
- `winABS.apl` - the ergonomic layer above `windows` and `raw_memory`:
  temporary UTF-16 buffers, basic static-window creation, lifecycle helpers,
  RGB values, and small compatible-DC backbuffer presentation helpers for
  solid surfaces, crosses, rectangle batches, and `gfx` frame command buffers.
  `Backbuffer` keeps one bitmap open across multiple drawing calls and presents
  the completed frame once.
  `ProcessHandle` offers `start(application, command_line)`,
  `wait(milliseconds)`, `exit_code()`, and `close()`; the last method closes
  both Win32 handles and retires their APL capabilities. Its editable
  `directory`, `creation_flags`, and `inherit_handles` fields configure launch.
  `Pipe` owns an anonymous Win32 byte pipe. `open(inheritable)` creates its
  endpoints; `write(bytes)` and `read(capacity)` use synchronous Win32 I/O;
  `close_writer()`, `close_reader()`, and `close()` release both the OS handles
  and their APL capabilities.
  `ProcessHandle.start_piped` builds three such pipes for stdin, stdout, and
  stderr and uses a `STARTUPINFOEXW` handle list to inherit only the child's
  three endpoints. Its `write_stdin`, `read_stdout`, `read_stderr`, and
  `close_stdin` methods expose the parent endpoints. `poll_stdout`,
  `poll_stderr`, and `collect_output` drain both output streams with explicit
  byte and time limits.

`.aplmod` files are generated artifacts. Build them with:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_libraries.ps1
```

Developer builds are written to `build/libraries/`. Release modules are staged
under `dist/package/libraries/`; generated artifacts do not belong beside the
canonical `.apl` sources in this directory.
The developer CLI searches `build/libraries/` before the legacy source-adjacent
artifact location, so rebuilding cannot be masked by an older ignored module.

Library metadata lives beside the canonical source as `<name>.metadata.toml`.
It defines the library identity, namespace, description, and dependencies.
Dependencies are resolved transitively and cycle-checked before compilation;
their order in application source is irrelevant. The standalone Badian package
manager now owns the registry and lockfile workflow outside this source tree.
