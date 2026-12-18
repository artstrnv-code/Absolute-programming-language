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
`pick` control flow remains public-only. The only approved projection is the
small `secret::AUTO_VISIBLE_FLAG(asv) { ... }` red zone, which allows only
secret-dependent `if`/`match` decisions and a public boolean `VISIBLE` sink on
every path. `SASV` has no visible projection.

Future secret-branch work should also consider timing: equalize the execution
of approved secret-dependent branches where a fixed-work implementation is
possible. Merely padding branches to the same instruction count is insufficient
because memory access, allocation, FFI, and scheduling can remain observable.
Until a specific operation has a tested constant-time contract, reject
secret-dependent control flow outside that red zone. The red zone is a tested
security primitive, not a general-purpose escape hatch.

## Near-Term Sequence

1. Completed: public `exclude "symbol" << library` end to end,
   including linker behavior, diagnostics, regression coverage, and the
   packaged CLI/Studio toolchain.
2. Completed: classes and their agreed identity, initialization, output,
   inheritance, override, and exclusion rules.
3. Completed: the tracked raw-memory library and pointer table after the
   object model supplies suitable descriptors and identities.
4. Paused as of 2026-12-02: further Windows backend expansion. Its DLL/typed-call capability layer is
   implemented together with window registration, mutable window/control
   defaults, child controls, pointer-free decoded message dispatch, and
   RichEdit text/search, foreground/background/bold formatting with preserved
   undo, fonts, notification masks, scrolling, and focus. Menus, external
   icons, accelerators, configured file dialogs, synchronous/asynchronous
    process capture, cancellation, and streaming stdin, plus an overridable `WindowApplication`
    loop are also implemented. Native PE metadata and configurable application
    icons are linked into generated executables. Fixed WNDPROC, enumeration,
    timer, and thread callback endpoints are capability-gated and queued;
    owned window timers, control enablement, client invalidation, client-size
    queries, minimum-size constraints, batched backbuffer drawing for text,
    lines, rectangles, ellipses, and polygons, APL-owned `CreateProcessW`
    handles and anonymous stdin/stdout/stderr pipes with an explicit inherited
    handle list, keyboard
    accelerators, decoded mouse-wheel input, and scoped mouse capture for drag
    handling are also available for GUI orchestration. Synchronous callback dispatch into
    APL functions remains; its runtime boundary is specified in
    `docs/windows-callbacks.md`. Preserve and fix this working surface, but do
    not make full Win32 coverage a gate for other language work.
5. Improve the speed of compiled programs first. `abs build` now uses a release
   runtime; continue with typed native operations and measured inner-loop
   improvements. Keep compilation speed a separate metric.
6. Then broaden the usable baseline with networking, reliable diagnostics,
   common library gaps, and project tooling. The threads contract and its
   current host/portable implementations are complete; future work is limited
   to backend ports and native lowering. Build each addition against the
   smallest needed host primitives; full Windows or Linux API coverage is not
   a prerequisite.
7. Add a minimal tested Linux compilation path and system layer. Explore a
   focused database library and `automod` after the shared interfaces they
   require are stable; neither needs to become a core-language feature.
   Keep WebAssembly as a separate target after the Linux path proves the
   platform split. Decide its runtime and thread contract before promising
   compatibility with native train programs.
8. Reduce the Rust bridge from the build and runtime path after the measured
   performance and target work has stable acceptance tests.
9. Define a freestanding APL target: startup, linking, runtime, and a
   hardware-facing library boundary. This is the milestone for beginning OS
   development in APL. OS, threads, Linux, and library work can then continue
   in parallel; each delivered target still needs a tested compiler path.
   Use that boundary as the starting point for a KolibriOS target, with its own
   executable format and runtime acceptance tests.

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

The package manager follows the network library rather than preceding it. It
should be written primarily in APL and use the same TOML metadata consumed by
the compiler. The installer-owned library directory is immutable; user
packages live under `%LOCALAPPDATA%\APL\packages`, while projects may pin local
dependencies without changing the global store.

The first source modules are math, console, bit operations, calendar datetime,
deterministic random operations, monotonic timers, crypto, classes, tracked raw
memory, filesystem, portable `sys`/`path`, the host-backed threads contract,
and the initial Windows system module. The experimental `net` contract now has a portable host TCP
backend, with minimal TLS-backed `httpA` and `wssA` layers implemented above
it. These layers intentionally omit persistent HTTP and advanced WebSocket
frames. Other
planned packages include wall-clock time, text, formatting, containers,
higher-level allocators, foreign interfaces, build/packaging, databases, code
modification, and the full Linux system module.

`automod` is planned with two versions: a wider VM implementation and a
compiled implementation for the operations that can be supported there. The
exact shared and backend-specific operations are still to be designed; VM-only
operations must be identified explicitly when compiling a program.

The lightweight `threads` package is complete for the current host and
portable backends: M:N virtual trains, exclusive state-owning stations, a
statically checked directed movement graph, FIFO admission, guarded entry,
private initialized thread state, `join`/`cancel`/`recover`, and explicit
snapshot or ownership transfer are covered by executable examples. The
intrinsic API is shipped through the explicit `threads` contract module. The
remaining thread work is native lowering and later platform ports, not a new
language contract. The full contract is recorded in `docs/threads.md`.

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

## Per-Key Dictionary Lock Depth (Proposed)

Add `std::lockIt(dict, key)` and `std::unlockIt(dict, key)` so one key can
advance through its reserve values without moving every other key. Define how
per-key depth combines with the existing dictionary-wide `lock` and `unlock`
before implementation.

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
