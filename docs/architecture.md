# Architecture

## Repository Layers

- `apl_parser` - host AST parser and executable-structure validation support.
- `apl_raw_memory` - shared tracked allocation table, address validation, and
  indirect-call boundary used by portable and native runtimes.
- `apl_core` - types, protection model, and reference semantic checks.
- `apl_ir` - host IR structures and lowering support.
- `apl_runtime` - reference and bootstrap-hosted runtime behavior.
- `apl_compiler` - bridges into the APL-written compiler, artifacts, libraries,
  native lowering, and package generation.
- `apl_cli` - command-line orchestration and process I/O.
- `apl_studio` - Windows RichEdit editor, native build shell, and source
  debugger over the shared parser/compiler/runtime layers.
- `std/*.apl` - APL-owned frontend, IR, linker, verifier, VM, ABI, assembly,
  native, artifact, and bootstrap implementation.
- `std/classes.apl` - APL-owned validation and lowering for the class surface.
- `std/structures.apl` - APL-owned copied-structure validation, surface export,
  and functional field lowering.
- `std/raw_memory.apl` - APL-owned lifetime-attribute validation and lowering.
- `libraries/classes.apl` - stable object identities, ancestry, and per-instance
  field tables shared by portable and native execution.

## Current Execution Path

For ordinary CLI and Studio execution, the host validates the source boundary,
resolves requested module files relative to the source, invokes the APL-written
portable compiler, verifies the linked artifact, and hosts the portable VM.
The source-facing namespace separator is `::`; compatibility internals may use
the older dotted symbol representation.

Class declarations are consumed by the APL-written frontend before ordinary
semantic checking. They lower to constructors, typed field accessors, and
polymorphic dispatch functions over the `classes` module. The module stores
stable handles and object records in APL data, so portable and native paths use
one object model instead of separate host object heaps.

Structure declarations are lowered earlier into tagged value constructors,
runtime type guards, and typed getter/setter functions. Setters copy the field
vector and return a rebuilt record, giving nested field assignment value
semantics in both portable and native paths without a second object heap.
Structure surfaces travel in `.aplmod` symbol tables; cyclic by-value layouts
are rejected before IR generation.

When a later module declares a descendant of an imported class, class lowering
regenerates dispatch functions for the affected imported ancestors. Program
composition overlays only matching compiler-owned `aplclass.dispatch.*`
functions from later layers before ordinary duplicate validation and
reachability linking. This lets a base method compiled in one module dispatch
to an override introduced by another without allowing general last-writer-wins
symbol replacement.

Named modules are resolved first from the source file's `libraries/` directory.
If a module is absent there, installed tools fall back to the `libraries/`
directory beside `apl.exe` or `apl_studio.exe`. Local project modules therefore
remain authoritative while release packages can ship a shared standard set.

## Studio Paths

Studio F5 uses the same linked portable compiler and VM path as normal source
execution. F7 invokes native lowering, builds the generated release package,
and copies the chosen `.exe`. The generated package links `APL_BUILD_METADATA`
as PE `RCDATA` and, when declared by the sibling source build manifest, embeds
the application icon before Studio copies the final executable.

Debug parsing produces structural statement paths and source coordinates.
`apl_runtime` carries those coordinates beside compiled statement opcodes and
emits snapshots from the live execution state. Secret values are replaced by
protection labels inside the runtime before a snapshot reaches Studio. The
current debugger handles the source program and standard builtins; stepping
into named precompiled modules remains partial until module source maps exist.

## Native Direction

The current native path can lower linked APL into target-neutral low IR, apply
platform ABI decisions, emit x86-64 textual assembly, and construct packages.
It remains a bootstrap path. The intended end state emits platform objects and
links native executables without requiring the Rust runtime for ordinary APL
programs.

### APL host boundary

`std/host.apl` is the named boundary between APL runtime policy and target
primitives. It exposes process information, filesystem, process, and network
operations as ordinary APL functions. `std/vm.apl` calls this boundary, so the
VM's dispatch and policy remain APL-owned; only the function bodies in
`std/host.apl` name `std::...` host primitives.

The boundary is intentionally small and explicit. A target can replace those
functions with DLL calls, libc/syscalls, or generated ABI stubs without
rewriting the VM. Standalone `.aplmod` compilation imports these host
signatures when a library calls `host::...`, but exports only the module's own
symbols; the host contract never becomes an accidental library dependency.

Tracked raw memory is deliberately a separate safety backend for now. The
public `memory::malloc`, `load`, `mark`, `free`, and `call` surface is APL-owned
and enforces the capability/state rules, while the descriptor table and native
byte access remain in `apl_raw_memory`. Moving that table into APL is possible,
but it must preserve stable IDs, ownership origins, use-after-free checks, and
the `@marked`/`@collector`/`@flee` scopes; it is not a prerequisite for the
host-boundary bootstrap.

Process arguments already enter the APL VM through the ordinary `input` path.
CLI-launched native programs receive an `APLARGS2` length-framed environment
transport containing the already-normalized slots; the native runtime only
decodes that transport. Directly launching an executable still accepts the
legacy argv spelling as a compatibility fallback. The startup policy therefore stays in APL as well. Code generation follows the
same split: `std/native.apl` and `std/assembly.apl` lower and emit machine
code in APL, while the target linker is the remaining platform service.

The portable linked-run bridge now transports raw flag/value pairs and lets
`bootstrap.parse_input_arguments_report` validate `-1` and `-name` bindings.
Rust still owns the byte-level process transport; duplicate flags, identifier
rules, and numbered-slot conversion are APL policy.

`std/launch.apl` is the next layer above that transport.  Its
`launch.run_linked_report` function owns linked-image loading, argument
normalization, VM execution, and the length-framed `APLRUN2` result.  The
generated bridge now only collects transport fields and calls this function.

The compiler also exposes `normalize_input_arguments_with_apl`; source `run`,
threaded `run`, and `run-ir` pass its normalized result directly to the Rust
VM.  The CLI no longer decides the argument grammar, and the VM receives a
typed binding map rather than raw flags.

Native toolchain requests use the same explicit framing. Successful responses
are persisted under the prelude cache (or `APL_NATIVE_REQUEST_CACHE_DIR`) using
the compiler executable identity and the full request as the key. This does
not change the ABI or trust model; it only prevents an unchanged large driver
from being lowered again on every bootstrap invocation.

The linked bootstrap compiler artifact is cached by the standard module,
runtime module, and rendered driver source. A release staging run therefore
does the expensive link only when one of those inputs changes.

Each standard-plus-bridge VM program is compiled once per compiler process and
then reused with new input vectors.  This keeps the APL launch policy intact
without paying the full prelude compilation cost for every bridge request.

`run-linked` and generated `.apllink` launchers use the same normalized map.
Their transport carries typed numeric/name keys to
`launch.run_linked_bound_report`; the Rust side does not parse or reinterpret
the flag spelling on that path.

The interactive native launcher uses the same normalized map: it does not
forward raw `-flag value` pairs to `NativeContext`; it serializes numeric and
named bindings into `APL_INPUT_ARGUMENTS_FRAME`. The old native argv parser is
kept only so a user-started executable remains backwards compatible.

Launch failures now pass through `launch.fail_report`, while linked execution
uses `launch.emit_run_report` for status, exit-code, and output framing.  Rust
parses only that transport frame; it does not choose the APL flow outcome.

### Native self-bootstrap

`build-native-toolchain` creates a seed executable and stores its APL driver in
`source/native_toolchain.apl`. `build-native-toolchain-selfhost` sends that
source through the seed executable using the `APLNREQ1`/`APLNATIVE1` protocol,
then packages the returned assembly as a new toolchain. This is the native
self-host path for the compiler passes (lexer through assembly emitter); the
release-profile acceptance run is deliberately separate because lowering the
large embedded driver is still expensive. Rust remains the package/link
boundary for this generation.

## Generated Data

`target/` is Cargo output. `build/` contains generated APL artifacts and nested
packages. Neither directory is source or documentation, both are ignored by
Git, and both may be removed with `tools/clean_workspace.ps1`. The maintained
Studio build script stages the release executable at
`dist/package/apl_studio.exe`; that is the only user-facing binary path.

`tools/build_release.ps1` stages the CLI, Studio, compiled modules, sources,
the APL compiler sources, the bootstrap native runtime, examples, and
documentation under `dist/package`, then creates a portable ZIP and SHA-256
checksum. `installer/windows/apl.iss` consumes the same stage so the portable
archive and installer cannot silently diverge. `apl-distribution.toml`
describes this installed layout for tools that need to locate components.
The developer-facing `dist/package/apl_studio.exe` uses the exact same staged
tree as the ZIP and installer, so there is no second user-facing Studio binary.
