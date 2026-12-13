# APL Active Context

This file is the short handoff for active development. It records only the
current direction and verified project boundary. Detailed historical notes are
preserved in `docs/history/APL_CONTEXT-bootstrap-2026-10-25.md`.

## Current Phase

APL has completed the current host-backed threads milestone after stabilization
of classes, copied structures, raw memory, and the Windows foundation. The
next phase is the native toolchain: typed lowering, COFF/PE linking through
`lld-link`/`link.exe`, and a measured reduction of the Rust build/runtime
bridge. The active Windows API remains split into explicit
`DLLfunc` imports in `libraries/windows.apl` and APL conveniences in
`libraries/winABS.apl`. It covers a bootstrap STATIC window, UTF-16 buffers,
common child controls, text access with password masking checks, custom window
classes, queued WNDPROC_DEFAULT messages, WM_PAINT backbuffer redraws, resource
retirement, an APL message loop, and basic GDI backbuffer drawing for shapes and
UTF-16 text. Basic edit selection, replacement, undo, and clipboard commands
are now exposed through `winABS`, along with RichEdit selection/line queries,
scroll control, event masks, Unicode search, undo/redo, and character formatting
for editor work. Direct synchronous reentry into arbitrary APL callbacks
remains unfinished.

The thread contract is now implemented for both the Rust M:N host runtime and
the APL-owned portable VM. Stations have exclusive ownership, guarded moves,
parked continuations, private train baggage, explicit transfer operations, and
spawn/join/cancel/recover controls. Native assembly lowering of train bodies is
intentionally a later backend stage; `apl build` uses the portable IR
host-runtime backend for these programs.

The APL layer now creates `RICHEDIT50W` and supports standard selection,
replacement, undo/redo, clipboard messages, color/background/bold/italic/
underline/font formatting, selection and visible-line queries, change
notifications, Unicode search, a length-aware whole-document UTF-16 read, and
bounded UTF-16 range reads through `EM_GETTEXTRANGE`. The whole-document read
still uses one `GETTEXTEX` call and is limited by its DWORD byte count and
available memory; asynchronous child-process management remains Rust-backed.
`winABS::rich_edit_replace_all` now replaces non-overlapping forward matches,
advances by the replacement's UTF-16 length, and returns both completion state
and the number of edits already applied. Its example demonstrates whole-word
replacement in a RichEdit control.
The Windows process API now also has an interactive stdin path: start a child
with its pipe open, write lines as prompts arrive, and send EOF explicitly.
Each write now reports completion from the pipe writer (or reports a closed
pipe) instead of treating an enqueued chunk as delivered;
`windows_interactive_process.apl` demonstrates two sequential input writes.
`winABS::wait_callback_timeout` now gives an APL callback loop a finite wait
before it polls asynchronous process output, avoiding both busy-spinning and
an indefinitely blocked message wait. It dispatches pending messages and
returns explicit callback, timeout, quit, or Win32-error statuses.
`examples/windows_process_timeout.apl` demonstrates timed process polling with
message dispatch between checks.
`winABS` now exports editable `WindowConfig` and `ControlConfig` classes with
`create` methods over the stable host-managed window and control identities.
`WindowConfig` also accepts initial position, Win32 style, and extended-style
values; `examples/windows_config.apl` demonstrates the fields.
`winABS` also exposes checkbox state helpers, a non-editable dropdown, and a
single-selection list box. Both string controls provide add/delete/clear,
count, and selection operations. `winABS` also decodes queued `WM_COMMAND`
fields and compares a control's opaque identity to its event source.
`examples/windows_dropdown.apl` demonstrates handling `CBN_SELCHANGE` and
updating a label without unpacking raw Win32 fields in application code.
`winABS::is_accelerator_command(event, id)` distinguishes keyboard shortcuts
from menu and control notifications. `windows_accelerators.apl` uses this
predicate: comparing the entire packed `wParam` with the command ID lost the
accelerator's high-word marker and prevented the F5/Ctrl+S branches firing.
The source layer now adds `wait_callback_accelerated_timeout` to combine
keyboard shortcuts with bounded waits for asynchronous process polling.
Its portable/native acceptance test is still pending; packaged modules have
not yet been refreshed for this additional API.
Custom WNDPROC callback queues copy RichEdit `EN_SELCHANGE` fields before the
temporary `WM_NOTIFY` structure expires; APL can consume the stable range via
`winABS::rich_edit_selection_change`.
See `docs/windows.md` for the active boundary.

The previously reported DLL-module compiler hang was not reproduced as a
failure: the full debug build finished in about 28 seconds and produced the
same artifact as release. The staged message-loop example's `invalid loaded
image` was caused by missing `winABS.metadata.toml`, which left dependencies
out of the link; restoring metadata made `--check` pass.
On 2026-11-26, a separate portable-package mismatch was fixed: its CLI predated
the current Windows callback modules. Rebuilding the CLI and refreshing
`dist/package/apl.exe` restored the `WNDPROC_DEFAULT` callback kind.
The portable native compiler also had stale copies of `apl_native_runtime`,
`apl_crypto`, `apl_raw_memory`, and `apl_windows`; refreshing those sources made
`compile-native windows_menu.apl` link successfully from the packaged CLI.
On 2026-11-26, RichEdit gained a length-aware whole-document reader; its
`windows` and `winABS` modules were rebuilt and synchronized to the build,
examples, and portable-package library folders. Both `apl --check examples/windows_edit_text.apl`
and a clean-target `apl compile-native examples/windows_menu.apl` succeeded. A
previous run using the shared interactive Cargo target reported unresolved
crate APIs; its `windows_menu_compiled_native` cache directory was cleared so
the next `apl run windows_menu.apl` rebuilds those dependencies.
The same APL surface now exposes selection, visible-line, scrolling, font, and
RichEdit event-mask operations, Unicode forward search with case and whole-word
flags, range background colors, underline/italic formatting, and undo/redo
controls. `windows_rich_edit_change.apl`, `windows_rich_edit_find.apl`, and
`windows_rich_edit_format.apl` compile against the refreshed modules and
demonstrate change notifications, search selection, and character formatting.
`windows_rich_edit_ranges.apl` demonstrates bounded range reads. The `winABS`
module must be built against a current `raw_memory.aplmod`; the older November 5
artifact triggered a checker runtime error while building `winABS`.
On 2026-11-26, callback-backed windows gained a copied `EN_SELCHANGE` payload
so APL can update caret/selection state without dereferencing transient Win32
notification pointers. `windows_rich_edit_selection.apl` demonstrates it.
The `windows`/`winABS` menu API also exposes checked and enabled command state
through direct User32 imports; `windows_menu_state.apl` demonstrates changing
both states from APL event branches.
Mouse-wheel messages are now copied into the window event queue, and
`winABS::mouse_wheel_delta` decodes signed vertical or horizontal deltas.
`windows_mouse_wheel.apl` demonstrates the event path.
Left, middle, and right button events now share the same coordinate decoder;
`winABS` also verifies mouse capture ownership before release, with a drag
example in `windows_mouse_coordinates.apl`. Capture-loss events are queued with
their raw HWND cleared so drag state can be reset without exposing a foreign
window handle.
The GDI backbuffer now includes batched filled ellipses with separate outline
color and width, plus filled polygons built from APL point lists and a scoped
temporary `POINT` buffer. `winABS::invalidate(window, erase)` schedules a full-client
`WM_PAINT` without exposing a `RECT`; `windows_redraw.apl` changes drawing state
from a mouse event and redraws on the queued paint event. The polygon, ellipse,
and redraw examples pass `apl --check`. Refreshed `windows.aplmod` and
`winABS.aplmod` are
synchronized across the six existing development, examples, release, and
portable-package library directories.
Common `windows.VK_*` virtual-key constants now cover editing/navigation keys,
digits, Latin letters, and F1–F12; the accelerator example uses `VK_F5` and
`VK_S` instead of numeric key codes.

`examples/windows_layout.apl` demonstrates an editor-style resizable layout:
`WM_SIZE` updates the source, input, and output RichEdit controls through
`winABS::client_size` and `winABS::set_bounds`. The example passes
`apl --check`; live GUI resize behavior has not yet been exercised here.

Current priorities:

1. Keep one reproducible CLI, Studio, release, and installation workflow.
2. Minimize and classify failures before fixing them.
3. Keep user examples separate from implementation test programs.
4. Keep current behavior separate from proposed language design.
5. Preserve the self-hosted bootstrap while reducing dependence on the Rust
   host over time.
6. Finish the Windows acceptance layer, then remove the Rust bridge from the
   APL-written compiler path before beginning the Linux backend.

Typed native specialization is recorded in the roadmap but is intentionally
paused. The current verified backend continues to use the dynamic runtime ABI.

APL Studio now has one canonical release at `dist/package/apl_studio.exe`. Its
implemented editor/build/debug boundary is recorded in `docs/studio.md`.
Standard library sources now live under `libraries/`; release packaging and
installer behavior are recorded in `docs/installation.md`.
The portable payload includes the embedded CLI/Studio compiler, its APL source,
standard `.aplmod` files, and the bootstrap native runtime. F7 no longer
depends on a repository checkout or network access, though its final link still
uses Cargo.

## Current Executable Contract

Executable source has one explicit entry point:

```apl
AVInt std::main() {
  out "hello\n"
  return 0
}
```

Standard callable functions use `std::` unless `using namespace std` or a valid
`nc` declaration opens the namespace. Core syntax such as `out`, `return`,
operators, and security primitives is not rewritten as a standard function.
Library modules remain entrypoint-free.

## Repaired Regression Gate

The postfix increment/decrement, Float-to-Int, expression-valued `while`
limit, shortened `main`, `match`/loop-handler, and explicit-error regressions
are repaired. Their minimized sources live in `tests/regressions/fixed/`.
`tests/regressions/open/` currently contains the minimized missing-position
P1. The Rust compiler/runtime suites have 22 diagnostic-contract failures:
two compiler tests and twenty runtime tests expect `semantic error at
line:column`, while the portable checker currently emits only the semantic
message. Functional core, parser, IR, native-runtime, raw-memory, crypto, and
Windows unit suites remain green. The shared symptom is minimized in
`tests/regressions/open/p1_missing_semantic_position.apl`; this is one
stabilization item, not 22 language-semantics failures.

Implemented control-flow additions are non-fallthrough `match`, `while limit`
and initial-condition `while else`, plus non-catchable
`return(ERR=[message][code])`. APL does not plan to add exception-based
`try`/`catch`/`except`; recoverable failures remain explicit return values.

## Agreed Design And Current Boundary

- Libraries use APL source where possible and native host code only at system
  boundaries. TOML identity, namespace, description, and dependency metadata
  are implemented with transitive order-independent resolution and cycle
  checks; an ordered multi-source/load manifest remains planned.
- Namespaces use `library::symbol`; implemented `using namespace` permits exactly one
  namespace, while `nc` opens several only after link-time conflict checking.
- Identity-bearing classes are implemented through `include >> classes`, with
  mandatory `__init__`, typed fields, stable handles, single inheritance,
  explicit override/exclusion, polymorphic dispatch, and `__out__`.
- C-like `struct` values are implemented without a support include: typed
  defaulted fields, zero-argument construction, nested functional updates,
  copied assignment, cycle rejection, and `.aplmod` surface export work in
  portable and native paths.
- A construction is readable call syntax which captures typed arguments and
  forwards them to an ordinary function. The function remains the practical
  implementation; the construction owns no independent runtime behavior.
- The long-term compiler target is native PE/ELF/Mach-O output, with AppImage
  as packaging around a Linux executable and a future freestanding profile for
  OS work.
- Current native EXEs still route dynamic values, integer comparisons, and list
  access through runtime ABI calls. A future, currently paused performance pass
  specializes proven `AVInt` and homogeneous integer-list inner loops into
  direct machine arithmetic and bounds-checked load/store operations.
- APL Studio is intended to become an APL-written systems-library acceptance
  milestone after `fs`/`path`/`sys` and the `windows`/`linux` backends mature.
- The planned `threads` library follows the Windows and Linux system libraries.
  It uses M:N virtual threads moving through exclusive state-owning stations;
  directed FIFO routes, guarded admission, private initialized thread state,
  and explicit snapshots or ownership transfer form its safety contract. The
  normative future-design note is `docs/threads.md`.
- The implemented `raw_memory` table distinguishes owned APL allocations from external
  addresses registered by `memory::load(...)`. Releasing an external registration
  only detaches it from the table; it never frees or clears the underlying
  memory.
- `memory::call` accepts only a live table entry with explicit execute
  permission and a declared ABI signature. Records keep `origin`
  (`user`/`runtime`/`load`) separate from lifecycle state.
- `include >> windows` now owns DLL identities and registers every resolved
  export in that same table. Closing a DLL unloads all attached procedure
  capabilities. The bootstrap Win64 dispatcher supports typed integer/pointer
  signatures with up to sixteen arguments; aggregate/callback FFI remains
  unfinished.
- Windows also owns menu, icon, and accelerator identities. The APL `winABS`
  layer supplies `WindowConfig` and `ControlConfig` plus menu, control, and
  drawing helpers. Callback events are consumed as queued argument lists;
  there is no shipped `WindowApplication` dispatcher in the current DLL-based
  layer.
- A sibling `<source>.build.toml` can declare a Windows `.ico`. Native packages
  link it as group icon resource 1 together with `APL_BUILD_METADATA`; the
  runtime exposes it through `windows::load_resource_icon`.
- `windows::create_callback` creates a runtime-owned, fixed-signature callback
  capability. Invocations queue their arguments and return a configured value;
  destroyed trampoline slots are never reused. Direct reentry into an APL
  function remains intentionally unfinished until executable capability leases
  can survive nested VM execution without permitting DLL-unload use-after-free.
- Window timers are owned through the same checked window identities and emit
  decoded `WM_TIMER` events. Enable/disable and whole-client invalidation are
  exposed without accepting raw HWNDs, covering Studio highlight debounce and
  repaint scheduling. Client-area queries return ordinary dimensions, while
  minimum-size constraints are enforced through an internal
  `WM_GETMINMAXINFO` handler without exposing pointer-bearing Win32 structs.
- Windows owns asynchronous child-process identities as well. Polling exposes
  accumulated stdout/stderr without blocking; wait and terminate consume the
  identity and return the same `ProcessResult` shape as synchronous execution.
  A `KILL_ON_JOB_CLOSE` Job Object owns each child tree so Studio cancellation
  cannot strand compiler subprocesses.
- Raw memory uses two-phase release: `memory::mark(ptr)` revokes access and queues an
  owned allocation, while parameterless `memory::free()` releases every queued
  allocation. Marking a borrowed `load` record only unregisters it.
- Implemented scope attributes are `@marked` (mark allocations made in a function
  or whole loop), `@collector` (mark unreachable owned allocations on exit),
  and intentional `@flee` (run batch `free()` on exit; "flee" is deliberate).
  Combined exit order is mark, collect, then free.
- `@marked` is a strictly non-escaping temporary arena. Raw IDs, addresses,
  slices, and aliases created inside cannot be returned or stored outside;
  only copied/computed values may leave the scope.

## Source Of Truth

- Current status: `docs/status.md`
- Implemented language surface: `docs/language.md`
- Compiler organization: `docs/architecture.md`
- Future design: `docs/roadmap.md`
- Test layout: `tests/README.md`
- Installation and releases: `docs/installation.md`
- Windows system boundary: `docs/windows.md`
- Planned safe concurrency model: `docs/threads.md`

When implementation changes, update the relevant focused document and this
handoff only if the project boundary or priority changed.
