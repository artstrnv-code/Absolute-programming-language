# Roadmap And Design Boundary

This document contains future work. Nothing here is current syntax unless the
status document says it is implemented.

## Stabilization First

1. Keep the repaired regression gate green.
2. Add one manifest-driven runner for the APL corpus.
3. Differentially test host, portable bootstrap, Studio, and native paths.
4. Align diagnostics and remove stale compatibility behavior deliberately.
5. Resume language growth only after the regression gate is green.

The implicit-flow rule is now explicit: ordinary `if`, `while`, `match`, and
`pick` control flow remains public-only. Approved projections use the small
`secret::AUTO_VISIBLE_FLAG(asv) { ... }` and bounded
`secret::AUTO_VISIBLE_INT(asv, min, max) { ... }` red zones. They allow only
secret-dependent `if`/`match`/`TIMED_IF` decisions and a public `VISIBLE` sink
on every path. `SASV` has no visible projection.

Future secret-branch work should also consider timing: equalize the execution
of approved secret-dependent branches where a fixed-work implementation is
possible. Merely padding branches to the same instruction count is insufficient
because memory access, allocation, FFI, and scheduling can remain observable.
Until a specific operation has a tested constant-time contract, reject
secret-dependent control flow outside that red zone. The red zone is a tested
security primitive, not a general-purpose escape hatch.

## Near-Term Sequence

Updated 2026-12-27. The first bootstrap sequence is complete through the
portable release package and the initial Linux ELF slice. The next work is
ordered by leverage rather than by operating-system API coverage:

1. **Stabilization and release gate.** Keep the regression gate green; the
   manifest-driven corpus runner is now in `tests/corpus.json` and
   `tools/run_corpus.ps1`, and its `-CompareCli` mode has passed host/portable
   differential checks. Next cover Studio/native paths and finish source-position
   diagnostics. Remove compatibility behavior deliberately instead of making it
   another permanent frontend.
2. **Project metadata and static resources.** The first slice is implemented:
   `proj.meta.toml` describes project identity, entrypoint, target, output
   kind, icon, and `resources.embed`; native packages now carry a deterministic
   bundle and the `resource` library reads it by logical name. Finish the
   remaining target-specific staging for ELF/AppImage and richer metadata
   validation before treating the package contract as stable.
3. **APL data files.** The first source-shaped `.apd` slice is implemented.
   `data::read` is a compile-time overlay with `force` and `soft` modes;
   `data::getline` and `data::count` are explicit runtime readers. Typed
   declarations, AV/ASV labels, lists, dictionaries, and `NONE` are preserved;
   SASV serialization is rejected until a sealed format exists. Executable APL
   statements are never accepted as data. Struct-valued records remain a
   follow-up once the source-level struct value representation is finalized.
4. **Named arguments.** Implemented as `foo(param, looped=true)` for
   readability while keeping declaration order strict. Names annotate
   positions; they never reorder, default, or dynamically dispatch parameters.
   The checker validates names, types, and secrecy, then erases the labels
   before runtime lowering.
5. **Graphics in two layers.** The first target-neutral `gfx` command-buffer
   slice is implemented: validated frame values, background clearing, batched
  rectangles/lines/ellipses, and read-only metadata queries work without a
  window or backend. The Win32 backbuffer adapter is now implemented through
  `winABS::paint_gfx_frame`; next add Vulkan/wgpu and the higher-level animation
  layer with immutable frame handles, named fragments, loop modes, and
  non-blocking `update`/`play` operations.
6. **Native optimization and platform expansion.** Continue measured typed
   lowering and call-site fusion, then make Linux ELF/AppImage repeatable and
   define the WASM runtime/thread contract. AArch64 and KolibriOS follow the
   shared ABI and freestanding startup work.
7. **Resume self-hosting and Studio rewrite later.** The APL-owned launcher,
   input validation, status framing, and caches remain in place, but further
   Rust-bridge reduction is paused until the resource/data/graphics contracts
   are stable. Studio migration to APL starts only after those system APIs can
   replace the existing Rust/Win32 shell incrementally.

The goal is useful breadth rather than complete coverage of one operating
system API. Resume major Windows library work only when a concrete program
needs it and the common language and tooling gaps no longer block that program.

## Error Model

APL deliberately does not plan to add `try`/`catch`/`except` exceptions. A
recoverable failure is represented by an ordinary returned value and checked
by the caller. `return(ERR=[message][code])` is the explicit, non-catchable
escape for terminating the whole program with a process code. This keeps
exceptions from becoming a hidden and expensive control-flow mechanism.

## Libraries

Libraries are APL source by default, with Rust or native code at system
boundaries. Current packages use `<name>.metadata.toml` for identity,
namespace, description, and transitive dependencies. An ordered multi-source
or native-load manifest plus exported constructions remains package-format
work. Source order does not control dependency resolution.

The low-level `emit-module` command writes one `.aplmod`. The user-facing
`apl build-lib <source.apl> [output.aplmod]` command is implemented for a
single source and resolves its included dependencies. Metadata-driven
multi-source builds and a dedicated library-check command remain package-format
work.

The package manager follows the network library rather than preceding it. The
first standalone `badian` implementation now owns package metadata, stable IDs,
dependency records, lockfile checksums, ZIP/tar archive selection, an explicit
`in dir` store override, and `publish from <repository-url>` validation. It is
written primarily in APL and uses the same explicit metadata style as the
compiler; the separate registry remains a small APD index served by a repository
workflow. The installer-owned library directory is immutable; the default
project-local store is `.badian/packages`, while `in dir <path>` selects a
shared or machine-wide store without changing the package identity.

The first source modules are math, console, bit operations, calendar datetime,
deterministic random operations, monotonic timers, crypto, classes, tracked raw
memory, filesystem, portable `sys`/`path`, the host-backed threads contract,
and the initial Windows system module. The experimental `net` contract now has a portable host TCP
backend, with minimal TLS-backed `httpA` and `wssA` layers implemented above
it. These layers intentionally omit persistent HTTP and advanced WebSocket
frames. Other planned packages include wall-clock time, text, formatting,
containers, higher-level allocators, foreign interfaces, build/packaging,
databases, and the full Linux system module. Automatic source modification is
intentionally not part of the current roadmap.

The lightweight `threads` package is complete for the current host and
portable backends: M:N virtual trains, exclusive state-owning stations, a
statically checked directed movement graph, FIFO admission, guarded entry,
private initialized thread state, `join`/`cancel`/`recover`, and explicit
snapshot or ownership transfer are covered by executable examples. The
intrinsic API is shipped through the explicit `threads` contract module. The
remaining thread work is native lowering and later platform ports, not a new
language contract. The full contract is recorded in `docs/threads.md`.

## Project Metadata And Resources

Projects use a root `proj.meta.toml` for build-facing metadata rather than
scattering flags through shell commands. The first implementation covers the
project name and version, entrypoint, target, output kind, application icon,
and a list of resources to embed. Resource paths are normalized relative to the
project root, duplicate logical names are rejected, and the resulting bundle
is deterministic. The `resource` APL library exposes read-only text/bytes,
existence, size, and prefix listing; `apl run` uses the same logical names from
the project root, while native packages embed the bytes. The old sibling
`file.build.toml` icon form remains a compatibility fallback.

Small and medium resources such as `.ico`, `.png`, audio, and shader files may
be linked into the executable. The runtime sees them through logical names and
read-only handles; target-specific packaging decides whether the bytes become
a PE resource, an ELF section, or an AppImage `AppDir` file. Resource data is
not executable APL code.

## APL Data Format

`.apd` is a source-shaped data format, not a JSON replacement with an implicit
dynamic object model. The implemented slice stores typed declarations and
values, including per-value `AV`/`ASV` labels, lists, dictionaries, and `NONE`.
Struct-valued records are reserved for the next data-format revision.

`data::read("force", "file.apd")` is a compile-time overlay: matching
declarations replace source defaults, while `soft` leaves existing declarations
untouched and fills only missing names. The checker validates types, secrecy,
and source positions before an executable is produced. Runtime data loading is
separate: `data::getline(index, path)` returns one parsed value with its type
and protection, and `data::count(path)` reports the number of logical records.
The runtime parser accepts literals and data containers only; it never executes
functions or statements from an `.apd` file. Open `SASV` values cannot be
serialized without an explicit sealed/encrypted operation.

## Named Arguments

Calls may annotate any positional argument for readability:

```apl
foo(param, looped=true)
```

Names are checked against the declared parameter at the same position. They do
not reorder arguments, create defaults, or change the runtime ABI; after
checking, the labels are erased. Unknown, duplicated, or out-of-order names are
compile errors, and parameter names travel in `.aplmod` signatures for
separately compiled libraries.

## Graphics

Graphics will have two layers. The low-level `gfx` contract owns surfaces,
textures, buffers, drawing, and presentation behind a target-neutral backend
(initially Vulkan, `wgpu`, or another suitable system backend). The higher-level
animation layer owns immutable frame handles, named fragments, loop modes, and
non-blocking playback/update operations. It should support operations equivalent
to creating a frame list, defining a fragment over an inclusive frame range,
and playing that fragment without exposing backend pointers or requiring a
global animation state.

## Data And Object Facilities

Classes are implemented as identity-bearing reference objects with explicit
initialization, inheritance controls, override/polymorphism, and output hooks.
Structures are implemented as independent C-like copied values with typed
defaulted fields, nested updates, no identity, and no inheritance or methods.
Direct structure output and parameterized/generic structure types remain
future design work.

Planned class work includes explicit operator methods such as `__+__`,
`__-__`, `__*__`, `__/__`, and the corresponding hooks for the other supported
operators. They will allow domain objects to participate in ordinary
expressions, for example matrix multiplication or `car / car2`, by lowering
the operator to a class method call. Before implementation, the dispatch rules
for the left and right operands, inheritance/override behavior, permitted
return values, and the separate treatment of unary, comparison, and compound
assignment operators must be fixed. This is future object-model syntax, not a
current language feature.

Protected class variants also need an explicit method contract. Before adding
ASV/SASV forms of user-defined types, define which methods each protection
level may call and whether a class can declare a deliberately narrower method
surface for protected instances. Field reads, writes, aliases, inherited
methods, operator methods, arguments, and return values must preserve at least
the strongest protection involved and must never provide an implicit
declassification path. `__out__`, serialization, containers, FFI/native
calls, addresses, and other observable channels need separate ASV/SASV rules;
SASV objects in particular must retain the existing runtime-only boundary.
Any method that intentionally returns public information derived from a
protected object must be an explicit, narrowly specified security primitive,
not an ordinary class method. The exact declaration syntax and prohibition
table remain TODO items for design review before implementation.

### Typed Security Signatures

Planned function and method signatures should explicitly declare the value
type and protection requirement of every parameter and of the return value.
The preferred final contract makes these declarations mandatory rather than
optional, including for class methods and public library APIs, so the checker
and `.aplmod` interface can validate calls without inspecting an
implementation body. Migration syntax for existing untyped functions remains
to be designed.

The planned `anys` keyword means any secrecy level, not any value type. An
`anys` parameter accepts AV, ASV, or SASV while retaining the caller's actual
protection label inside the function. It does not declassify the value. An
`anys` return likewise preserves the computed protection level. Returning an
AV result from data accepted as `anys` must be rejected unless the operation is
an explicitly declared and narrowly audited security primitive. Exact syntax,
generic interaction, override compatibility, and whether inferred lambdas are
the only exception to mandatory signatures remain TODO design decisions.

`VTime` is not planned as an entrypoint-local type. The semantic checker must
reject direct `VTime` declarations inside `std::main`; executable boundaries
should use explicitly typed AV/ASV/SASV values and typed function signatures.
`VTime` remains available for dynamic internal temporaries where the language
contract permits it. The current compiler still accepts `VTime` in
`std::main`, so enforcing this boundary is an explicit compatibility-breaking
TODO rather than documented current behavior.

## Constructions

A construction is planned as readable syntax over function arguments. It
captures typed slots from a phrase and forwards them to an explicitly selected
ordinary function. It has no independent algorithm, state, or return model;
the target function remains the practical API and source of type/security
behavior. Construction overloading is not planned initially.

## Native And Systems Work

Long-term work includes object emission, PE/ELF/Mach-O linking, AppImage and ISO
packaging, hardware/system libraries, higher-level allocation policies, and a
freestanding runtime suitable for operating-system development.

Typed specialization is underway. A public `AVInt` updated by `+=` or `-=`
with an integer literal now uses a checked machine add/sub after a runtime slot
guard. Comparisons of two public `AVInt` names in branch conditions use a
specialized runtime branch. Shadowed names, `NONE`, and protected values fall
back to the general runtime path; checked arithmetic still rejects overflow.
Broader arithmetic and proven
homogeneous integer-list indexing/replacement still need native lowering;
dynamic `VTime` and mixed lists retain the general path. A worst-case 600-element
bubble-sort benchmark in `examples/bubble_sort_datetime.apl` is the initial
inspection/performance regression: release output must remain sorted, and its
assembly should progressively lose calls from the inner loop. The current
benchmark uses dynamic `VTime` variables. `examples/native_int_loop.apl`
measures the `AVInt` update and comparison path separately. A generated while
loop with only one literal `AVInt` update, two public integer operands, and
empty `else`/`limit` bodies can now run in one checked native runtime call.
The runtime first verifies the slots and falls back to the original loop if
their types, secrecy, or scope do not match. Iteration limits and arithmetic
overflow retain their ordinary behavior.

On a local Windows x64 run (2026-12-02), the release benchmark fell from about
1.9-2.0 s to 1.0-1.2 s after fusing common load/constant/binary and named-get
sequences and skipping a full protection scan for public-list `set`. The
generated program's static runtime call sites fell from 491 to 415. These are
workload and machine-specific measurements; dynamic list access remains a
separate optimization target.

On the same Windows x64 host, two million iterations of
`examples/native_int_loop.apl` took about 1.8 s with the earlier release
backend, 0.6 s with the typed update/compare paths, and 28-29 ms with the
simple whole-loop path after warm-up (2026-12-02). One first run took 173 ms.
All executables printed `2000000`. This benchmark is intentionally narrow;
it does not measure general loops, other arithmetic, or list-heavy programs.

The compiled `get(list, index + integer_literal)` path now avoids the
intermediate runtime loads and addition when the list and index are public and
the index is an integer. Other inputs use the original instructions. On the
same Windows x64 host, repeated runs of the 600-element bubble-sort example
reported about 920-937 ms before this change and 828-841 ms afterward
(2026-12-03), with the same sorted output.

The proposed `automod` capture `}: result` writes into a previously declared
variable. It does not declare one implicitly. A compiled dynamic call has an
explicit finite target set; its call targets must have compatible contracts.

### Tracked External Addresses

The implemented memory library registers an address that was not allocated by
APL using
`load(address, ...)`. Registration creates a table ID and
turns later pointer operations through that ID into legal APL memory requests.
It does not prove that the operating system has mapped the address, transfer
ownership to APL, or make an otherwise invalid address safe to access.

Memory-table records therefore carry an ownership kind. An APL allocation is
owned: releasing it calls the allocator and leaves its stable ID as a dead
historical record. A loaded address is external/borrowed: releasing it only
removes its live registration from the table and must never free, overwrite,
or clear the underlying address. This distinction also prevents an accidental
release of special addresses such as `0x00` from becoming a write operation.

The current API checks the registered byte range, read/write/execute
permissions, duplicate historical registrations, and explicit call ABI.
Sub-address descriptors and concurrent unloading remain future extensions;
neither is implied permission to dereference an arbitrary numeric address.

## Per-Key Dictionary Lock Depth (Implemented)

`std::lockIt(dict, key)` and `std::unlockIt(dict, key)` adjust reserve depth for
one key in portable and native execution. The active reserve index is the sum
of dictionary-wide depth and that key's local depth. Unknown keys and
unlocking a key at local depth zero are errors. See [dictionaries.md](dictionaries.md).

## Studio Self-Hosting

APL Studio should ultimately be rewritten in APL as a systems-library
acceptance milestone. The path starts with `fs`, `path`, `sys`, and process
support, followed by platform libraries such as `windows` and `linux`. The
Windows backend must expose window registration, the message loop, RichEdit,
dialogs, resources, and process execution without forcing ordinary APL code to
repeat raw Win32 defaults. A small native launcher may remain temporarily, but
editor, build, run, and debug orchestration should move into APL.

This rewrite begins only after the system-library contracts and native linker
boundary are stable; it is not a reason to extend the current Rust Studio in
two competing directions.
