# Implementation Status

Updated: 2026-12-30.

## Implemented

- Rust lexer/parser/checker/runtime reference layers.
- APL-written lexer, parser, semantic checker, IR, linker, verifier, portable
  VM, artifact handling, and bootstrap driver.
- Portable linked artifacts and named `.aplmod` libraries.
- Canonical APL library sources for `math`, `con`, `bitops`, `datetime`,
  `random`, `timer`, `classes`, and `raw_memory`, with reproducible module
  compilation.
- Source composition with `include`, `exclude`, `using namespace`, and `nc`.
- Explicit executable entry `AVInt std::main()`.
- CLI check/run, artifact, bootstrap, native-lowering, and package commands.
- `tests/corpus.json` and `tools/run_corpus.ps1` provide a manifest-driven
  cross-stage regression gate with expected exit codes and output contracts;
  `-CompareCli` has passed the same seven cases against separate host and
  packaged CLIs.
- Win32 APL Studio with a RichEdit source editor, lexer-backed highlighting,
  line numbers, delimiter assistance, find/replace, diagnostic navigation,
  input/output panes, F5 portable run, F7 native EXE build, and source debugger.
- Runtime source maps and debug snapshots with breakpoints, continue/pause/stop,
  step into/over/out, call stacks, and ASV/SASV value redaction.
- Target-neutral native IR, ABI lowering, and x86-64 assembly prototypes.
- Typed absolute variables, `VTime`, protection levels, lists, indexing,
  slicing, functions, conditions, bounded loops, `pick`, and flow control.
- Named call labels such as `foo(value, looped=true)` are parsed and checked
  against the declared parameter positions. Labels are erased before IR/runtime
  lowering, so the existing calling ABI remains unchanged.
- Typed dictionary entries with text and numeric keys, per-key protection,
  reserve values, dictionary-wide `lock`/`unlock`, and per-key `lockIt`/
  `unlockIt` in portable and native execution. Global and local depths add to
  select the active reserve value.
- Qualified `std::add/get/set/pop` calls preserve dynamic list protection;
  zero-step slices fail consistently with an explicit runtime diagnostic.
- Postfix `++`/`--`, expression-valued loop limits, finite Float-to-Int
  truncation, and shortened `main` with an open `std` namespace.
- Non-fallthrough `match` with multiple values, inclusive ranges, and
  `case default`; cause-specific `while limit` and `while else` handlers.
- `return(ERR=[message][code])` propagates through calls and preserves an
  explicit process exit code in portable and native execution.
- Mutable-list protection propagates across tracked `VTime` aliases. JSON
  conversion and typed JSON input reject malformed values.
- Portable and Rust native runtimes expose monotonic timer builtins with
  accumulated start/pause/resume behavior.
- `std/host.apl` is now the explicit APL-owned host boundary for process
  information, filesystem, process execution, networking, monotonic clocks,
  and UTC time. `fs`, `sys`, `process`, `net`, `httpA`, `wssA`, `datetime`, and
  `timer` route through that boundary; standalone module builds import its
  signatures without exporting an accidental host dependency.
- Portable linked execution now passes raw command-line flag/value pairs into
  `bootstrap.parse_input_arguments_report`; APL owns named/numbered input
  validation and duplicate detection, while Rust remains the transport layer.
- `std/launch.apl` now owns linked launch orchestration and the `APLRUN2`
  status/output frame. The generated bridge is reduced to collecting stdin and
  raw argument fields before calling `launch.run_linked_report`.
- Source, threaded, and IR CLI execution now normalize command-line arguments
  through the same APL launch validator before entering the VM. Rust runtime
  APIs consume the resulting binding map through explicit numbered-argument
  entry points.
- `run-linked` and generated linked binaries use the same bound launch path;
  raw flag parsing remains only in compatibility APIs and the native process
  fallback while that boundary is being retired. CLI-launched native programs
  receive normalized `APLARGS2` bindings through `APL_INPUT_ARGUMENTS_FRAME`.
- Standard and runtime `.aplmod` artifacts are cached by a source fingerprint
  under `APL_PRELUDE_CACHE_DIR`, `CARGO_TARGET_DIR`, or the local `target`
  directory. A cache entry is accepted only when it is a valid `APLMOD3`
  artifact, so changing any embedded `std/*.apl` source automatically selects
  a new entry.
- Successful requests sent to an already-built native APL toolchain are also
  cached by the executable identity and the complete framed request. Repeating
  the same self-host build therefore reuses its assembly response; cache
  writes are best effort and can be redirected with
  `APL_NATIVE_REQUEST_CACHE_DIR`.
- The linked bootstrap compiler artifact has its own content-addressed cache,
  so release staging no longer relinks the large compiler driver when the
  standard/runtime modules and driver source are unchanged.
- Windows release packages warm that cache during staging and ship it beside
  `apl.exe` in `prelude-cache`, avoiding the first-run bootstrap penalty for
  portable users.
- The native self-host acceptance gate is release-profile aware and respects an
  external `CARGO_TARGET_DIR`; its cold APL lowering path remains a measured
  performance bottleneck rather than an unverified claim of instant bootstrap.
- Within one compiler process, the validated AST of the standard prelude is
  also retained; compiler bridges parse only their small request body before
  executing against that template.
- The compiled standard-plus-bridge VM is retained per bridge for the lifetime
  of the compiler process, so repeated `run`, library, and lowering requests do
  not recompile the same APL bridge.
- Compiler bridges route failure flow through `launch.fail_report`; linked
  status, exit-code, and output framing remain in `std/launch.apl`.
- Reproducible Windows release staging with the embedded compiler, self-hosted
  sources, standard modules, bootstrap native runtime, ZIP/checksum generation,
  and a per-user Inno Setup installer definition.
- The `0.2.0-beta.1` portable Windows package was rebuilt and verified with
  `apl --check`, `abs version`, the package verifier, and a SHA-256 sidecar.
  The package contains one CLI, one Studio, `abs`, standard libraries, sources,
  examples, tests, and vendored native crates.
- Native self-bootstrap: a seed APL toolchain can compile its own driver and
  produce the next toolchain generation. The remaining boundary is the Rust
  package writer/linker and the audited native runtime crate.
- Identity-bearing classes through the `classes` module: mandatory `__init__`,
  typed fields, stable IDs and aliases, single inheritance, explicit override,
  inherited-method exclusion, polymorphic dispatch, and `__out__` hooks in
  portable and native execution.
- C-like copied structures with typed/defaulted fields, zero-argument
  construction, nested field reads and compound updates, cyclic-layout
  rejection, runtime guards for values returned by untyped functions, and
  `.aplmod` surface export in portable and native execution.
- Tracked raw memory through `include >> raw_memory`: stable non-reused IDs,
  owned allocation/reallocation and borrowed records, bounded byte access, source-aware `where`,
  executable ABI registration and `call`, two-phase `mark/free`, and
  `@marked`/`@collector`/`@flee` scopes in portable and native execution.
- Host-backed and APL-owned `threads`: M:N virtual trains, exclusive state-owning stations,
  checked directed routes, FIFO guarded admission, private train baggage,
  `join`/`cancel`/`recover`, and snapshot or ownership transfer. The explicit
  `threads` contract module is included in portable release packaging. The
  Rust checker now type-checks private and station fields inside train bodies;
  `apl build`/`compile-auto` preserve and execute those bodies through the
  portable IR host-runtime backend. The APL-owned VM now also initializes
  stations, executes train bodies with stackless continuations through nested
  `if`/`while`/`match`/`pick` blocks, performs guarded moves, and parks trains
  until a later station update. Native assembly lowering remains a separate
  backend stage.
- The target-neutral `gfx` library provides validated frame values, background
  clearing, rectangle/line/ellipse command recording, and frame dimensions and
  command-count queries. `winABS::paint_gfx_frame` now consumes that buffer
  through one Win32 backbuffer presentation; Vulkan/wgpu and animation remain
  separate stages.
- Initial Windows system module through `include >> windows`: opaque DLL
  identities, capability-registered exports, typed Win64 integer/pointer calls
  with up to sixteen arguments, automatic revocation on `FreeLibrary`, UTF-16
  conversion, `MessageBoxW`, default window registration/creation, opaque
  window identities, and blocking/nonblocking message dispatch in portable and
  native paths.
- Class-aware `.aplmod` exports preserve public class fields, constructors, and
  methods across separately compiled libraries. The Windows module uses this
  for its editable `WindowConfig` and declares its `classes` dependency in
  TOML metadata.
- Imported base classes can be extended by descendants in later `.aplmod`
  layers or application source. Compiler-owned ancestor dispatch tables are
  regenerated and overlaid so inherited methods see external overrides in
  portable and native execution.
- Win32 window events cross into APL through an explicit per-thread queue and
  `windows::next_event()` rather than a reentrant callback into the VM.
  `WM_COMMAND` and `WM_NOTIFY` are decoded to stable source identity,
  notification code, and control ID without exposing native pointer values;
  `WindowEvent` supplies named APL fields and predicates.
- Initial Win32 child controls use stable APL identities and an editable
  `ControlConfig`. Static, button, edit, and RichEdit classes can be created;
  text and geometry can be updated, and `WM_COMMAND`/`WM_NOTIFY` events resolve
  their originating control to a stable identity instead of exposing `HWND`.
  Destroying a parent immediately revokes the identities of every child that
  Win32 destroys with it.
- Edit/RichEdit controls expose safe selection ranges, selection replacement,
  and line counts in portable and native execution. UTF-16 buffers and
  `SendMessageW` pointers remain inside the Windows host boundary.
- RichEdit foreground/background/bold formatting and font face/size changes
  preserve both the user's selection and undo history. Undo/redo, notification
  masks, focus, vertical scrolling, and native Unicode range search remain
  behind pointer-free APL contracts.
- Windows child processes can be run without a console window using a string
  argument list, captured stdin/stdout/stderr, an optional working directory,
  and an explicit exit code. They can also be started asynchronously, polled
  for accumulated output, waited for, or terminated through stable identities.
  Win32 Job Objects clean up the owned process tree on termination or host exit.
  `ProcessResult` and `ProcessSnapshot` provide named fields without exposing
  process or pipe handles.

## Partial

- Native output is a bootstrap backend, not yet the final independent compiler
  and linker toolchain. It still represents ordinary values through the
  dynamic runtime ABI, so typed integer arithmetic, comparisons, and list
  indexing emit calls rather than specialized machine operations.
- Library composition uses TOML metadata with transitive, order-independent
  dependency resolution and cycle checks. The standalone APL-written Badian
  manager now owns package metadata, stable IDs, dependency records, lockfile
  checksums, archive selection, explicit `in dir` stores, and `publish from`
  repository validation. Version solving remains intentionally minimal while
  the registry format settles.
- Project metadata and static resources have an initial implementation:
  `proj.meta.toml` drives icon/resource discovery, deterministic bundles are
  embedded in native packages, and the `resource` library exposes read-only
  logical-name access in both native execution and `apl run`. ELF packages
  embed the same bundle; AppImage staging now copies a declared PNG/SVG icon
  into the AppDir while delegating final assembly to `appimagetool`. Richer
  manifest validation remains open.
- The installer recipe is implemented, but release installers are not yet
  code-signed and require Inno Setup 6 to build locally. Native F7 builds no
  longer require a source checkout or network access, but still require an
  external Cargo toolchain for the final link.
- Diagnostics are useful but still differ between host validation and the
  portable frontend in some paths.
- `tests/corpus.json` and `tools/run_corpus.ps1` drive the cross-stage corpus
  gate; the seven current cases pass against both host and packaged CLIs.
- Studio debugging currently executes the checked host runtime representation;
  named external `.aplmod` modules do not yet carry source maps for stepping.
- Ordinary `if`, `while`, `match`, `pick`, and thread guards enforce the
  public-control contract. The only approved implicit-flow primitive is the
  tested `secret::AUTO_VISIBLE_FLAG` and bounded `AUTO_VISIBLE_INT` red zones,
  which expose only an explicit public `VISIBLE` Bool or ranged Int; `SASV`
  remains opaque.
- The Windows implementation is split between `windows` (typed DLL imports,
  constants, and capability operations) and `winABS` (APL wrappers and editable
  `WindowConfig`/`ControlConfig` classes). It includes generic child creation,
  RichEdit formatting, fonts, undo, event masks, scrolling, focus, search,
  process capture and interactive stdin, native file dialogs, menus, icons,
  accelerators, callback queues, and backbuffer drawing. APL callback events
  are consumed by explicit wait functions; synchronous reentry into arbitrary
  APL functions and a polymorphic `WindowApplication` dispatcher are not part
  of the current DLL-based layer. The Win64 FFI currently supports
  integer/pointer signatures only and uses a fixed sixteen-argument bootstrap
  dispatcher.
  Owned window timers now feed `WM_TIMER` through the decoded event queue, and
  window/control enable plus invalidation operations cover Studio debounce and
  repaint orchestration without exposing raw HWNDs. Client-area queries and
  owned minimum-size constraints provide resize/layout state without exposing
  `RECT` or `MINMAXINFO` pointers. The APL `winABS` layer redraws text, lines,
  rectangles, ellipses, and polygons through a temporary backbuffer; polygon
  point arrays stay inside a scoped raw-memory buffer. Timed event waits let
  applications poll running processes while keeping their window responsive.
- The `net` module now exposes raw TCP, certificate-verified TLS, and UDP
  handles (`connect`, `tls_connect`, `listen`, `accept`, `send`, `receive`,
  `udp_bind`, `udp_send_to`, `udp_receive_from`, `close`, and timeout
  configuration). The portable and native runtimes implement the same
  capability contract. `httpA` adds text HTTP/1.1 requests, HTTPS helpers, and
  chunked-transfer decoding. `wssA` adds TLS Upgrade, masked frames with
  extended lengths, continuation reassembly, automatic ping replies, and
  explicit ping/pong/close helpers. Persistent HTTP pooling, compression,
  HTTP/2, and WebSocket extensions remain planned.
- The first Linux native slice now lowers to SysV/ELF for
  `x86_64-unknown-linux-gnu`; target-aware Cargo output is placed under
  `target/<triple>/...`. Linux native smoke tests cover console, filesystem,
  raw memory/allocations, TCP, UDP, certificate-verified TLS through Rustls with
  bundled `webpki-roots`, and synchronous child processes. The Linux package
  builder ships the APL CLI, standard modules (including `sys` and `path`),
  metadata, and the APL-written ABS tool; `abs build` produces runnable ELF
  files. The filesystem layer also exposes canonical paths, deterministic
  directory listing, directory checks, file sizes, rename, and recursive
  cleanup through `fs::canonicalize`, `fs::list`, `fs::is_dir`, `fs::size`,
  `fs::rename`, and `fs::remove_all`.
  The portable `sys` layer also exposes process ID, hostname, executable path,
  and temporary-directory discovery on Linux.
  The complete CLI acceptance suite also passes on this target for classes,
  console input, crypto, datetime, lists, math, networking, raw memory,
  structures, threads, and timers through both portable and native paths.
  The full `tools/test_linux.sh` gate passed in Ubuntu WSL on 2026-12-27;
  every Linux test group reported zero failures before the package smoke.
  The existing `dist/APL-linux-x64` package was also executed in WSL on
  2026-12-27 after the documented `chmod +x`: `abs hello` returned `world`
  and `apl --check examples/linux_hello.apl` returned the expected portable
  linked-program result. A full rebuild remains dependent on Cargo being
  installed in the selected WSL distribution.
  Windows `native-tls`/OpenSSL
  dependencies are not pulled into the Linux target. A full Linux release
  build still requires a Linux Rust/Cargo toolchain. AppImage output is staged
  by ABS and delegated to an external `appimagetool` runtime.

## Open Regressions

There are currently no open regression sources. The former P0 class
`__out__` leak is covered by
`tests/regressions/fixed/p0_class_secret_out.apl`: an `ASV` field used by an
output hook is rejected during checking before the program can run. Semantic
diagnostics now retain source positions for unknown variables, including the
minimized P1 case moved to
`tests/regressions/fixed/p1_missing_semantic_position.apl`.

The language contract is now explicit for three edge cases: `and` and `or`
evaluate both operands from left to right; `set` rejects indexes outside the
list; and splitting an empty source string with a non-empty separator returns
`[""]` (an empty separator still returns `NONE`). These cases should be added
to the regression corpus when its next edge-case pass is scheduled.

## Planned

- Construction syntax and optional future struct output facilities.
- Badian's richer version solving, registry search policy, and project
  dependency integration.
- Wall-clock time, text, formatting, containers, advanced networking, richer
  foreign signatures, build, and the remaining Windows layer; expansion of the existing math,
  console, random, timer, and datetime modules.
- Native object emission, platform linking, packaging, and freestanding/OS
  profiles.
- WASM, Kolibri, and AArch64 backends are deliberately after the Linux ELF
  slice; the current native ABI emitter accepts only x86-64 Windows and
  SysV/Linux targets.

Planned items are design commitments or candidates, not accepted syntax in the
current parser.

Exception handling is not planned. Recoverable library failures use returned
values; `ERR` is an explicit, non-catchable whole-program termination.
