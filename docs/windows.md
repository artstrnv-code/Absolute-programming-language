<!--
Historical pre-split documentation. It describes the retired monolithic
host-backed `windows` API and is retained only for migration context.

# Windows Library Contract

Status: partial. `include >> windows` provides the implemented Windows system
boundary in portable execution and native Windows executables. The current
slice covers DLL lifetime, typed Win64 procedure calls, UTF-16 conversion,
basic window creation, editable window/control configuration, common child
controls, safe decoded message dispatch, and the RichEdit operations needed by
an editor: text, selection, search, foreground/background/bold formatting,
undo/redo, notification masks, scrolling, focus, font face/size management, and
synchronous or asynchronous child-process execution with captured standard
streams. Native
open/save file dialogs are available through a small editable configuration
class. Stable owned menu trees support native menu bars and decoded commands.
Owned external `.ico` resources can be attached without exposing `HICON`, and
`wait_event()` provides an efficient blocking event step. Owned accelerator
tables translate keys in every blocking and nonblocking message-loop path.
`WindowApplication` supplies an overridable APL event-dispatch loop, including
subclasses declared outside the precompiled Windows module. Native builds embed
APL build metadata and may embed an application icon. Low-level callback
endpoints are available in five modes over four fixed Win32 signatures; synchronous reentry
into an APL function remains a later VM/runtime layer.

Window identities also expose the control-state operations needed by an
APL-written editor. `windows::enable_window(window, enabled)` changes whether a
window or control accepts input, and `windows::invalidate_window(window, erase)`
invalidates its full client area for repainting. Both reject unknown or already
destroyed identities instead of accepting a numeric HWND.

`windows::set_timer(window, timer_id, interval_ms)` creates or resets a repeating
window timer. Both numeric arguments must be positive and the interval must fit
`U32`; Windows may clamp very small intervals to its platform minimum. Timer
events have message `WM_TIMER`, carry `timer_id` in `wparam`, and are recognized
by `WindowEvent.is_timer(timer_id)`. `WindowApplication` routes them to
`on_timer(raw)`. `windows::kill_timer(window, timer_id)` stops the timer.

`windows::invalidate_window(window, erase)` schedules a native repaint.
`WM_PAINT` is exposed as `windows.WM_PAINT`, recognized by
`WindowEvent.is_paint()`, and routed by `WindowApplication` to
`on_paint(raw)`. This is an asynchronous notification delivered after
`DefWindowProcW` has validated the update region. It is not a live
`BeginPaint`/`EndPaint` context and must not be treated as an `HDC`. The current
APL `winABS::paint_backbuffer_*` helpers redraw through a temporary `GetDC`
after this notification; they do not retain the HDC or callback message data.

`windows::client_size(window)` returns the current drawable client area as
`[width, height]`. `windows::set_minimum_size(window, width, height)` installs
a positive minimum tracking size; passing zero for both dimensions clears it.
Mixed zero/positive and negative dimensions are rejected. `WindowConfig`
exposes the same policy through `minimum_width` and `minimum_height`, both zero
by default, and applies it during `create()`. The host handles
`WM_GETMINMAXINFO` internally: neither `RECT`, `MINMAXINFO`, nor an `HWND`
pointer crosses the APL boundary.

The module metadata declares `windows -> classes`. The compiler resolves this
dependency transitively and independently of source `include` order. Class
surface metadata is carried by `.aplmod`, so `WindowConfig` remains a real
typed class when consumed from the compiled Windows module; its implementation
does not need to be copied into the application.

## Capability Boundary

`windows::load_library(name)` calls `LoadLibraryW` and returns an opaque
library identity, not a module address. `windows::get_procedure(library, name,
argument_types, result_type)` resolves an export and immediately registers it
as an executable borrowed record in the shared raw-memory table. Its result is
the ordinary APL pointer descriptor:

```text
["APL_PTR_1", stable_id, address, "load"]
```

APL code cannot call the numeric address directly. `windows::call(procedure,
arguments)` accepts only a live registered descriptor/ID with the exact ABI
arity recorded by `get_procedure`. Pointer arguments may themselves be
raw-memory descriptors; the runtime resolves them to their registered address
immediately before the call.

`windows::close_library(library)` calls `FreeLibrary` and revokes every
procedure descriptor derived from that library. A later call through one of
those descriptors fails with an `unloaded` raw-memory state before control can
reach the stale address. Library and procedure identities are never reused.

## Win64 ABI Types

The implemented type names are `Int`, `I8`, `U8`, `I16`, `U16`, `I32`, `U32`,
`I64`, `U64`, `Ptr`, `Size`, `Bool`, and result-only `Void`. The same strings are
available as constants such as `windows::U32` and `windows::PTR`.

Arguments are range-checked before transfer. Narrow results are truncated to
their declared width and then sign- or zero-extended into APL's signed 64-bit
integer representation. `Bool` maps zero to false and any nonzero result to
true. `Void` discards the machine result and returns zero at the low-level
boundary. `Size` is an unsigned pointer-width integer; on the currently
supported x86-64 Windows target it is 64 bits.

The current bootstrap dispatcher supports up to sixteen integer/pointer
arguments on Windows. It follows the platform `system` convention, which on
x86-64 places the first four integer/pointer arguments in RCX, RDX, R8, and R9
and the remainder in stack slots with the required shadow space. Floating
point, vector, and aggregate-by-value signatures are not implemented yet.
Sixteen arguments are enough for the immediate Win32 bootstrap, but this fixed
match table is not the final arbitrary-signature FFI.

## Foreign Callback Endpoints

`windows::create_callback(kind, result)` creates a runtime-owned executable
capability with a statically typed Win32 trampoline. Supported kinds are
`CALLBACK_WNDPROC`, `CALLBACK_WNDPROC_DEFAULT`, `CALLBACK_ENUM_WINDOWS`,
`CALLBACK_TIMER`, and `CALLBACK_THREAD`. Their signatures are, respectively:

```text
(Ptr, U32, U64, I64) -> I64
(Ptr, U32, U64, I64) -> I64
(Ptr, I64) -> I32
(Ptr, U32, U64, U32) -> Void
(Ptr) -> U32
```

The descriptor can be passed wherever a Win32 API expects that callback type.
Pass result `0` for `CALLBACK_WNDPROC_DEFAULT`; its return value comes from
`DefWindowProcW`.
Each native invocation queues its public integer arguments. `CALLBACK_WNDPROC`,
`CALLBACK_ENUM_WINDOWS`, `CALLBACK_TIMER`, and `CALLBACK_THREAD` then return the
configured fixed result; timer callbacks require zero because their result is
`Void`. `CALLBACK_WNDPROC_DEFAULT` instead calls `DefWindowProcW` synchronously
and returns its result, while still queueing the copied arguments for later APL
handling. This keeps native message pointers valid for the default procedure
and provides ordinary Win32 behavior without reentering the VM. Queued `lparam`
values are integers and may refer to native data whose lifetime ended when the
callback returned; APL must not treat them as durable pointers.
`windows::next_callback(callback)` removes the oldest argument list or returns
`NONE`. `ForeignCallback(kind, result)` wraps the same lifecycle.

Window-procedure callback events normally have the four fields
`[hwnd, message, wparam, lparam]`. When the message is `WM_NOTIFY` with the
RichEdit `EN_SELCHANGE` code, the callback copies the notification while it is
still valid and queues ten fields:
`[hwnd, WM_NOTIFY, wparam, 0, source_hwnd, control_id, code, cpMin, cpMax,
seltyp]`. The pointer field is zero because the original `SELCHANGE` pointer
expires when the native callback returns. `winABS::rich_edit_selection_change`
decodes that event to `[control_hwnd, control_id, start, finish, selection_type]`.
Enable the notification with `EM_SETEVENTMASK` and `ENM_SELCHANGE`. The
notification carries the new range when the caret moves or the selection
changes, as defined by [Microsoft's `EN_SELCHANGE` reference](https://learn.microsoft.com/en-us/windows/win32/controls/en-selchange).

`windows::destroy_callback(callback)` revokes the raw-memory capability and
retires its trampoline permanently. A DLL retaining the old address therefore
receives zero rather than reaching freed state or a later callback. Each kind
currently has 64 process-lifetime slots, and each live endpoint buffers at most
4096 pending invocations before reporting overflow. `WM_MOUSEMOVE`, `WM_PAINT`,
`WM_MOVE`, and `WM_SIZE` events for the same window are coalesced to the newest
pending state, so resize/repaint storms do not fill the queue with stale geometry.
Button, keyboard, and other callback events retain their order. Callback pointers are owned
by the runtime and cannot be revoked through ordinary `memory::mark`.

The endpoint deliberately does not reenter the APL VM. Synchronous APL-function
callbacks require a VM entry contract that can keep the called DLL capability
alive across nested execution; detaching the executable address would permit a
DLL-unload use-after-free. Until that contract exists, callbacks that need an
argument-dependent immediate result must use a dedicated high-level Windows
wrapper instead of pretending that queued dispatch is synchronous.

## Public Helpers

- `windows::available()` reports whether the current runtime target is Windows.
- `windows::last_error()` exposes the current thread's `GetLastError` value.
- `windows::utf16(value)` returns NUL-terminated UTF-16LE bytes.
- `windows::message_box(text, caption, kind)` wraps `MessageBoxW` without
  requiring callers to allocate two temporary wide strings.
- `windows::run_process(program, arguments, stdin_text, working_directory)`
  starts a hidden child process, waits for completion, and returns
  `[exit_code, stdout, stderr]`. Arguments must be a list of strings; stdin is
  supplied as UTF-8 text. An empty working directory inherits the parent
  directory. `ProcessResult(raw)` provides named `exit_code`, `stdout`, and
  `stderr` fields without exposing process or pipe handles.
- `windows::start_process(program, arguments, stdin_text, working_directory)`
  starts the same hidden process without waiting and returns a stable opaque
  process identity. `windows::poll_process(process)` returns
  `[running, exit_code, stdout, stderr]`; while the process is running,
  `exit_code` is `NONE` and the two strings contain the output accumulated so
  far. `ProcessSnapshot(raw)` exposes those values as named fields.
- `windows::start_interactive_process(program, arguments, working_directory)`
  starts a hidden child with stdin left open. `windows::write_process_stdin`
  sends UTF-8 text without closing the pipe, allowing a caller to answer
  repeated `wait-in` prompts. Each call waits until the OS pipe write finishes;
  it returns false if the child has stopped accepting input. This avoids
  reporting success merely because text was queued for a background writer.
  `windows::close_process_stdin(process)` sends EOF and returns false if the
  pipe was already closed. `windows::wait_process(process)` closes stdin before
  waiting, so a child blocked until EOF can finish. The finite-input
  `start_process` keeps its existing behavior and closes stdin after queuing
  the provided text.
- `windows::wait_process(process)` waits for an asynchronous process and
  returns the ordinary process-result list. `windows::terminate_process` stops
  it and returns the same shape. Both operations consume the identity, so a
  later poll, wait, or termination fails instead of reaching a stale native
  process handle. Each process belongs to a Win32 Job Object configured with
  `KILL_ON_JOB_CLOSE`, so termination and host cleanup stop the owned child
  process tree rather than only its first PID.
- `windows::open_file_dialog(owner, title, initial_directory, file_name,
  filter_name, filter_pattern, default_extension)` and the matching
  `save_file_dialog` wrap the Unicode common-dialog API. `owner = 0` creates an
  unowned dialog; any other owner must be a live stable APL window identity.
  Success returns the selected path, cancellation returns `NONE`, and native
  common-dialog failures remain runtime errors.
- `FileDialogConfig` supplies editable dialog title, initial directory,
  suggested file name, filter label/pattern, and default extension. Its
  `open(owner)` and `save(owner)` methods keep Win32 buffers, double-NUL filter
  encoding, and `OPENFILENAMEW` details outside APL code.
- `windows::create_menu(popup)` creates a stable root or popup menu identity.
  `append_menu_item`, `append_submenu`, and `append_menu_separator` build its
  tree; command IDs must be in `1..65535` so `WM_COMMAND` never truncates them.
- `windows::set_menu(window, menu)` attaches a root menu and redraws the menu
  bar; passing zero removes the current menu. `set_menu_item_enabled` and
  `set_menu_item_checked` update command state and redraw an attached root.
  `destroy_menu(root)` detaches it if needed and recursively revokes every
  submenu identity. An owned submenu cannot be destroyed separately. Win32
  destroys an attached menu together with its window; the host mirrors that
  behavior by revoking the complete identity tree when the window closes.
- `Menu(popup)` wraps that lifecycle with `item`, `submenu`, `separator`,
  `attach`, `enable`, `check`, and explicit `destroy` methods. `submenu`
  accepts the child menu's stable `identity`.
- `windows::create_window(title, width, height)` registers APL's default class
  and returns an opaque stable window identity. The runtime supplies the module
  instance, cursor, background, `WndProc`, default position, and standard
  overlapped-window flags.
- `windows::load_icon(path, width, height)` loads an owned standalone `.ico`
  through Unicode `LoadImageW`; zero dimensions select the system icon size.
- `windows::load_resource_icon(resource, width, height)` loads an icon embedded
  in the current executable. The application icon generated by the native build
  pipeline is group resource `1`. It follows the same owned identity and
  destruction rules as `load_icon`.
  `set_window_icon(window, icon)` applies both large and small variants, and
  passing zero clears them. `destroy_icon(icon)` first removes the icon from
  every live APL window and then releases it, so `DestroyIcon` never sees a
  resource still in use.
- `Icon(path, width, height)` wraps that resource identity with `apply(window)`
  and explicit `destroy()` methods. `WindowConfig.icon` may hold the identity
  so a configured window receives it during `create()`.
- `windows::create_accelerators(entries)` creates an owned accelerator table
  from `[key, command, modifiers]` entries. Key and command values use the
  Win32 16-bit range; modifiers may combine `ACCEL_ALT`, `ACCEL_CONTROL`,
  `ACCEL_SHIFT`, and `ACCEL_NOINVERT`. `set_accelerators(window, table)`
  attaches or clears a table, and `destroy_accelerators(table)` safely detaches
  it from every window before releasing the native handle.
- `Accelerators(entries)` wraps that identity with `attach(window)` and
  `destroy()`. `WindowConfig.accelerators` attaches a table during `create()`.
  Accelerator keys arrive as ordinary decoded menu-style command events, and
  `WindowEvent.is_accelerator(command_id)` recognizes them without exposing
  `HACCEL` or message-packing details.
- `windows::show_window(window)` shows and updates a live window.
- `windows::destroy_window(window)` destroys it and invalidates the identity.
  Destroying a parent also immediately revokes every child-control identity
  destroyed by Win32, so a stale control ID cannot be used between destruction
  and the next message-pump step.
- `windows::run_message_loop()` blocks on `GetMessageW`, translates and
  dispatches messages, and returns the `WM_QUIT` exit code.
- `windows::pump_messages()` performs a nonblocking `PeekMessageW` pass and
  returns false after `WM_QUIT`.
- `windows::next_event()` returns `NONE` when the event queue is empty or
  `[window_id, message, wparam, lparam, source_id, code, control_id]` for the
  oldest captured event. `source_id` is the stable APL identity of the
  originating child control for `WM_COMMAND` and `WM_NOTIFY`; `code` is the
  decoded notification code and `control_id` is its numeric Win32 ID. Their
  pointer-bearing native `lparam` is replaced with zero, so the queue never
  leaks a child `HWND` or a temporary `NMHDR` pointer. Other captured messages
  retain their integral `lparam`. The queue is filled by `WndProc` and consumed
  explicitly by APL; Win32 never calls back into a running VM frame.
- `windows::wait_event()` first drains an already decoded event, otherwise
  blocks in one checked `GetMessageW`/`TranslateMessage`/`DispatchMessageW`
  step until a public event exists. It returns `NONE` only after `WM_QUIT`, so
  APL window loops can sleep instead of polling `pump_messages()`.
- `winABS::wait_callback_timeout(callback, milliseconds)` waits for a callback
  event while leaving time for periodic work such as child-process polling.
  It returns `[1, arguments]` for a callback, `[2, NONE]` on timeout,
  `[0, NONE]` on `WM_QUIT`, or `[-1, error_code]` for an invalid timeout or a
  Win32 wait failure.
- `WindowEvent(raw)` provides named `window`, `message`, `wparam`, `lparam`,
  `source`, `code`, and `control_id` fields over a value returned by
  `next_event()`. Its `is_message`, `is_from`, `is_command`, and
  `is_notification` methods avoid repeated list indexing.
  `is_menu(command_id)` recognizes menu-originated `WM_COMMAND` events without
  exposing their Win32 packing rules.
- `WindowApplication(window)` owns a blocking `wait_event()` loop and routes
  decoded messages through overridable `on_event`, `on_close`, `on_destroy`,
  `on_resize`, `on_menu`, `on_command`, and `on_notification` methods. Its
  `exit(code)` requests an orderly loop exit. Application source may subclass
  this class from the compiled module; inherited `run()` dispatches to the
  external overrides in portable and native builds.
- `windows::create_control(parent, class, text, id, x, y, width, height,
  style, extended_style)` creates a child control and returns an opaque stable
  identity. The shipped class constants cover `STATIC`, `BUTTON`, `EDIT`, and
  `RICHEDIT50W`; requesting RichEdit loads and retains `Msftedit.dll`
  automatically.
- `windows::set_window_text(identity, text)` and
  `windows::window_text(identity)` update/read window or control text.
- `windows::move_window(identity, x, y, width, height, repaint)` changes a
  window or control rectangle.
- `windows::selection(control)` returns `[start, end]` using full 32-bit
  UTF-16 character positions. Equal positions describe the caret.
- `windows::set_selection(control, start, end)` selects a range; `-1` retains
  the Win32 special selection behavior, while other positions must be
  nonnegative and ordered.
- `windows::replace_selection(control, text, can_undo)` inserts or replaces
  text at the current range without exposing the temporary UTF-16 pointer.
- `windows::line_count(control)` returns the logical/display line count used
  by Edit or RichEdit, including word-wrapped lines.
- `windows::rgb(red, green, blue)` validates three byte channels and returns a
  Win32 `COLORREF`, or `NONE` for an invalid channel.
- `windows::set_text_color(control, start, end, color)` applies a foreground
  color to a RichEdit range and restores the previous selection/caret. `end`
  may be `-1` to select through the end of the document.
- `windows::set_background_color(control, start, end, color)` and
  `windows::set_text_bold(control, start, end, enabled)` apply the other two
  syntax-highlighting attributes without changing the selection. All three
  formatting helpers suspend and resume RichEdit undo recording through TOM,
  so highlighting does not displace the user's most recent edit.
- `windows::set_text_font(control, start, end, face, points)` applies a
  nonempty font face of at most 31 UTF-16 units and a positive whole-point size.
  It uses the same selection restoration and undo suspension as highlighting;
  `end = -1` applies through the end of the document.
- `windows::can_undo/undo/can_redo/redo(control)` expose the RichEdit edit
  queues; `windows::clear_history(control)` deliberately empties both queues.
- `windows::event_mask(control)` and `windows::set_event_mask(control, mask)`
  read and replace the RichEdit notification mask. `enable_event` and
  `disable_event` update a single flag. Constants include `ENM_CHANGE`,
  `ENM_UPDATE`, `ENM_SCROLL`, `ENM_SCROLLEVENTS`, and `ENM_SELCHANGE`.
- `windows::first_visible_line(control)` and
  `windows::scroll_lines(control, lines)` support a synchronized line-number
  gutter. RichEdit ignores horizontal line-scroll arguments, so the APL API
  intentionally exposes only the meaningful vertical count.
- `windows::focus(window)` moves keyboard focus to a registered window or
  child control and confirms that it became the focused target.
- `windows::find_text(control, text, start, end, match_case, whole_word)`
  performs a forward Unicode RichEdit search. It returns `[start, end]` using
  UTF-16 positions or `NONE`; an empty search term is rejected so Find Next
  loops cannot stall on an empty match.
- `windows::i8/u8/i16/word/i32/dword/qword` perform checked conversion to
  common Win32 widths. `qword` covers the nonnegative half representable by
  APL `Int`; values above signed 64-bit range need a future unsigned value type.
- `windows::bool(value)` returns Win32 `TRUE` or `FALSE`.
- `WindowConfig` supplies editable `title`, `width`, `height`, initial `x`/`y`,
  Win32 `style`/`extended_style`, optional `minimum_width`/`minimum_height`,
  icon, and accelerator identity fields plus a `create()` method. It is a high-level
  configuration object and avoids
  repeating the low-level creation arguments at every call site.
- `ControlConfig` supplies editable class, text, numeric ID, position, size,
  style, and extended-style fields. Its defaults create a visible `STATIC`
  child, and `create(parent)` forwards only the resulting configuration to the
  runtime boundary.

Common message-box flags and result constants are provided under `windows::`.
The captured message constants currently include `WM_DESTROY`, `WM_MOVE`,
`WM_SIZE`, `WM_CLOSE`, `WM_NOTIFY`, `WM_COMMAND`, keyboard/character messages,
primary mouse-button/move messages, and vertical/horizontal mouse-wheel
messages. Unknown and internal messages continue directly to `DefWindowProcW`
without filling the APL queue.
Common decoded notification constants include `BN_CLICKED`, `EN_CHANGE`,
`EN_UPDATE`, and `EN_SELCHANGE`.
`DWORD`, `WORD`, and related values intentionally remain ordinary APL integers;
handles and pointers remain capability-bearing descriptors where APL owns the
lifetime contract.

## Example

```apl
include >> windows

AVInt std::main() {
  WindowConfig config = WindowConfig()
  config.title = "APL Windows library"
  config.width = 960
  config.height = 640

  VTime window = config.create()
  windows::show_window(window)
  return std::int(windows::run_message_loop())
}
```

## Native Resources

A Windows-native source may have a sibling build manifest. For `editor.apl`,
the manifest is `editor.build.toml`:

```toml
format = 1

[windows]
icon = "assets/editor.ico"
```

The icon path is relative to the source directory unless it is absolute. The
compiler validates the ICO container, embeds its images as `RT_ICON`, and emits
group icon resource `1`. Every Windows-native build also contains the named
`RT_RCDATA` resource `APL_BUILD_METADATA` with the APL producer marker.

Resources are linked by the generated package itself, so Studio F7,
`compile-native`, and a later manual `cargo build` produce the same executable.
APL code can obtain the configured icon with
`windows::load_resource_icon(1, 0, 0)`.

On non-Windows targets, pure helpers such as `utf16` remain available while
DLL and User32 operations fail explicitly rather than silently emulating
Windows behavior.

The default window procedure records the public event subset, delegates normal
handling to `DefWindowProcW`, and posts
`WM_QUIT` after the last APL window on the current thread is destroyed.
Fixed-signature low-level callback endpoints use the bounded queue described
above; direct synchronous dispatch into arbitrary APL functions is not implemented.
High-level APL handlers use `WindowApplication` over the safe event queue;
child-process streaming and cancellation use opaque owned process identities.

The host implementation follows the Win32 `EM_SETCHARFORMAT`/`CHARFORMAT2W`,
`EM_FINDTEXTEXW`/`FINDTEXTEXW`, and Text Object Model undo contracts. Their
pointer-bearing COM and message structures are intentionally not part of the
APL-facing API.
-->

# Windows Libraries

Status: active bootstrap layer. The old host-backed monolithic Windows API has
been replaced by two APL libraries with an explicit boundary:

- `windows` is the low-level Win32 layer. It exposes DLL declarations and
  constants without pretending that `HWND`, HDC, or GDI ownership is an
  ordinary APL integer.
- `winABS` is the ergonomic layer. It owns temporary UTF-16 buffers and wraps
  the small pieces of boilerplate needed for basic windows and backbuffer
  presentation.

`winABS::utf16_bytes(text)` converts UTF-8 through the declared
`kernel32::MultiByteToWideChar` import and returns NUL-terminated UTF-16LE
bytes. `winABS::wide_ptr(text)` places those bytes in tracked memory for Win32
calls; callers must release the returned descriptor when its lifetime ends.

`winABS::load_icon_file(path, width, height)` loads an owned `.ico` through
`user32::LoadImageW`; `(0, 0)` requests the default size. An icon can be
assigned to `CallbackWindowConfig.icon` before `create()`, or applied later
with `winABS::set_window_icon(window, icon)`. Call
`winABS::clear_window_icon(window)` before `winABS::destroy_icon(icon)`; the
application owns the icon until then. These helpers call User32 through the
APL DLL layer and retire the icon capability after destruction.

`Backbuffer` keeps one compatible bitmap and memory DC open for a frame. Call
`open(window, width, height)`, then combine `clear(color)`,
`fill_rect(x, y, width, height, color)`,
`line(x1, y1, x2, y2, color, pen_width)`, and `set_pixel(x, y, color)`.
`get_pixel(x, y)` reads the frame
before presentation. `present()` copies the completed frame to the window in
one `BitBlt`; `close()` restores the old bitmap and releases the GDI objects
and DC. Close a frame before destroying its window. See
[windows_frame_canvas.apl](../examples/windows_frame_canvas.apl) for a
repaintable window that reuses one `Backbuffer` object across frames.

`winABS::paint_gfx_frame(window, frame)` adapts the target-neutral `gfx`
command buffer to this backbuffer. It validates the frame, draws its
rectangles, lines, and ellipses into one temporary `Backbuffer`, presents once,
and closes the buffer. A malformed command or failed GDI operation returns
`false` before the frame is reported as successfully presented.

Both libraries are shipped as APL source and compiled to `.aplmod` with the
normal library builder. `winABS` depends on `windows`, `raw_memory`, `classes`,
`bitops`, and the target-neutral `gfx` contract;
include order in application source does not matter.

The [Win32 declaration generator](../tools/win32gen/README.md) projects
Microsoft's machine-readable Win32 metadata into separate APL DLL modules.
It reports unsupported signatures and leaves ownership-aware convenience
wrappers in `winABS` for manual review.

`winABS::WindowConfig` and `winABS::ControlConfig` are editable APL classes.
Set their public fields, then call `create()` or `create(parent)`. They return
the stable window and control identities used by the high-level event, menu,
timer, and text APIs.
`WindowConfig` supports a title, initial size and position, raw Win32 window
styles, minimum size, and optional icon and accelerator identities. Its
position defaults to `CW_USEDEFAULT`, and its style defaults to
`WS_OVERLAPPEDWINDOW`; `windows::` exposes common `WS_*` and `WS_EX_*` flags
for composing custom styles. Both style fields accept unsigned 32-bit values
stored in APL `Int`. `ControlConfig` supports its class, text, numeric ID,
position, dimensions, style, and extended style.

`CallbackWindowConfig` is the APL DLL-backed configuration for a previously
registered callback class. Set `class_name` and any of `title`, `x`, `y`,
`width`, `height`, `style`, and `extended_style`, then call `create()`. It
returns an owned window capability; release it with `winABS::destroy` or
`winABS::release_callback_surface`.

`ControlConfig.create(parent)` creates controls through the APL DLL layer and
assigns `GWLP_ID` after creation. IDs are limited to `0..65535`, the range
carried by `WM_COMMAND`'s low word. The ID is verified before the control is
returned. See [windows_control_config.apl](../examples/windows_control_config.apl).

## Low-Level `windows`

The low-level source begins with explicit capabilities:

```apl
include >> "kernel32.dll"
include >> "user32.dll"
include >> "gdi32.dll"
```

Its declarations use `DLLfunc`. ABI types are limited to machine values such
as `I32`, `U32`, `I64`, `U64`, `Ptr`, `Bool`, and result-only `Void`; they do
not become general declaration types in APL.

```apl
DLLfunc Ptr user32::GetDC(Ptr window)
DLLfunc Bool gdi32::BitBlt(
  Ptr destination, I32 x, I32 y, I32 width, I32 height,
  Ptr source, I32 source_x, I32 source_y, U32 raster_operation)
```

The `windows.WM_*` constants include basic paint, close, resize, command,
keyboard, left/middle/right mouse-button, mouse-move, vertical/horizontal
wheel, and mouse-capture-change messages used by the callback examples. Wheel
events preserve their native screen coordinates in
`lparam`; `winABS::mouse_wheel_position` converts them to a window's client
coordinates. Common virtual-key constants are available as `windows.VK_*`
for editing/navigation keys, digits, Latin letters, and F1–F12, including
`VK_RETURN`, `VK_ESCAPE`, `VK_LEFT`, `VK_A`, and `VK_F5`.

`Bool` is normalized at the ABI boundary: a returned zero becomes `false` and
any nonzero value becomes `true`. For an argument, APL `false` and `true` are
lowered precisely to machine `0` and `1`. A non-null `Ptr` result becomes an
opaque APL capability descriptor; a `Ptr` parameter accepts only a live
descriptor or the explicit null value `0`. A made-up nonzero integer is
rejected before it reaches a DLL. After the owning Win32 API releases an OS
resource, call `windows::retire(handle)` to revoke its APL capability.
`memory::call` remains restricted to a registered executable capability.

Some Win32 calls write a HANDLE into an output structure or pointer instead
of returning it. `windows::adopt_handle(raw)` registers a nonzero handle read
from such an output and returns an opaque, non-dereferenceable capability.
It cannot be used with `memory::read` or `memory::write`. The caller still owns
the OS handle: call the matching Win32 close function first, then
`windows::retire`. `CreatePipe` and `CreateProcessW` exercise this path in
portable and native tests.

Currently declared imports cover the first practical slice:

- Kernel32: process ID, errors, monotonic tick count, sleep, module handles,
  pipe and process creation, process wait and exit status, thread creation and
  exit status, thread ID, active processor count, event creation/set/reset,
  single/multiple-object waits, library/handle teardown, and process exit.
- User32: `MessageBoxW`, `CreateWindowExW`, `RegisterClassExW`,
  `UnregisterClassW`, window show/update/destroy, client rectangles, enabled
  state and keyboard focus, client invalidation, text reads and updates, password-character
  queries, coordinate conversion, menus and keyboard accelerators,
  `IsWindow`, message functions, and window device contexts.
- GDI32: compatible DCs and bitmaps, solid brushes and pens, object selection
  and deletion, `BitBlt`, `PatBlt`, `Ellipse`, `Polygon`, `SetPixel`, batched lines, and UTF-16 text
  output with explicit text color and transparent background mode.
- Comdlg32: `GetOpenFileNameW`, `GetSaveFileNameW`, and
  `CommDlgExtendedError`; `OPENFILENAMEW` is assembled inside `winABS`.

The raw thread/event imports are exercised by
[`windows_thread_primitives.apl`](../examples/windows_thread_primitives.apl).
`CreateThread` accepts a `CALLBACK_THREAD` endpoint and returns an owned handle;
wait for the thread, call `CloseHandle`, and retire its APL capability. That
callback queues its argument and returns a fixed code. It does not execute APL
code on the native thread. These blocking Win32 waits are host primitives for
worker management, not the virtual-thread parking mechanism.
The ABI declarations follow Microsoft's
[`CreateThread`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createthread),
[`CreateEventW`](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createeventw),
[`WaitForMultipleObjects`](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitformultipleobjects), and
[`GetExitCodeThread`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getexitcodethread)
signatures.

The source is intentionally incomplete. The bootstrap message loop is written
in APL. A `WNDPROC_DEFAULT` endpoint now queues messages while synchronously
delegating to `DefWindowProcW`, providing a safe starting point for custom
classes and APL-side event handling. Handlers that need to compute the native
return value still require synchronous VM reentry.

## High-Level `winABS`

`winABS` keeps convenience at the APL layer. It provides:

```apl
include >> winABS

AVInt std::main() {
  ProcessHandle child = ProcessHandle()
  if child.start("", "cmd.exe /D /C exit 7") != true {
    return 1
  }
  if child.wait(10000) == windows.WAIT_OBJECT_0 {
    out child.exit_code()
  }
  child.close()
  return 0
}
```

`ProcessHandle.start(application, command_line)` stores the process and
primary-thread handles plus `pid` and `tid`. An empty `application` lets
Windows find the executable from the command line. The command line is a
writable UTF-16 buffer because `CreateProcessW` may modify it. `wait` returns
the Win32 wait status; `exit_code` can return `259` while the process is still
running, so wait before treating it as a final status. `close` closes both OS
handles and retires their APL capabilities; it is safe to call again.
Set `directory`, `creation_flags`, or `inherit_handles` before `start` when
the defaults (inherited directory, zero flags, no handle inheritance) do not
fit the child process. `creation_flags` must fit an unsigned 32-bit value.
See [windows_process_handle.apl](../examples/windows_process_handle.apl)
for a complete executable example.

`Pipe` wraps an anonymous byte pipe entirely in APL. Call `open(false)`, then
`write(std::bytes(text))` and `read(capacity)`; reads return bytes. A read can
block until data is available. Close the writer to signal end of input; after
the buffered data is consumed, `read` returns empty bytes. `close_writer()`,
`close_reader()`, and `close()` release each Win32 HANDLE and retire its APL
capability. `close()` can be called again. A single read is limited to 1 MiB
and invalid capacities return `NONE`. See
[windows_pipe.apl](../examples/windows_pipe.apl) for a runnable example.

`ProcessHandle.start_piped(application, command_line)` redirects a child's
stdin, stdout, and stderr through three APL-owned anonymous pipes. The child
inherits only its three endpoints, using `STARTUPINFOEXW` and a handle list.
Use `write_stdin(bytes)` and `close_stdin()` to send input and EOF, then
`read_stdout(capacity)` and `read_stderr(capacity)` to consume byte output.
The reads are synchronous and can block while a child is still running.
`poll_stdout(capacity)` and `poll_stderr(capacity)` return `[status, bytes]`,
where status is `winABS.PIPE_PENDING`, `PIPE_DATA`, or `PIPE_EOF`; an error
returns `NONE`. After closing stdin, `collect_output(max_bytes, timeout_ms)`
alternates between both pipes, waits for exit, and returns
`[exit_code, stdout_bytes, stderr_bytes]`. Its byte limit covers both streams
combined. A timeout, I/O error, or exceeded limit returns `NONE`; the caller
still owns the process and must close it. `PeekNamedPipe` can itself delay on
a synchronous handle in a multithreaded process, so this is a polling helper
for the current single-threaded APL Win32 path, not an overlapped I/O API.
`close()` releases the remaining pipe and process handles. See
[windows_process_piped.apl](../examples/windows_process_piped.apl) and
[windows_process_capture.apl](../examples/windows_process_capture.apl).

- `winABS::wide_ptr(text)` - caller-scoped NUL-terminated UTF-16 pointer, or
  `NONE` if its temporary buffer cannot be allocated or written;
- `winABS::create_surface(title, width, height)` - a bootstrap top-level
  window using the built-in `STATIC` class;
- `winABS::register_window_class(name, callback)`,
  `winABS::create_callback_surface(...)`, and
  `winABS::unregister_window_class(name)` - a custom Win32 class backed by an
  owned `CALLBACK_WNDPROC_DEFAULT` endpoint;
- `winABS::create_callback_surface_configured(class_name, title, x, y, width,
  height, style, extended_style)` - create that registered class at a chosen
  position with explicit Win32 styles. It uses `CreateWindowExW` through the
  low-level DLL layer; the ordinary `create_callback_surface` supplies default
  position and `WS_OVERLAPPEDWINDOW`. See
  [windows_configured_surface.apl](../examples/windows_configured_surface.apl);
- `winABS::create_label(parent, text, x, y, width, height)`,
  `winABS::create_edit(...)`, `winABS::create_multiline_edit(...)`,
  `winABS::create_rich_edit(...)`,
  `winABS::create_readonly_multiline_edit(...)`,
  `winABS::create_password_edit(...)`, and `winABS::create_button(...)` -
  common child controls with standard class and visibility/tab-stop styles;
- `winABS::create_checkbox(parent, text, x, y, width, height)`,
  `winABS::is_checked(control)`, and `winABS::set_checked(control, checked)` -
  create and query an automatically toggling checkbox without exposing its
  Win32 button style or `BM_GETCHECK`/`BM_SETCHECK` messages;
- `winABS::create_dropdown(parent, x, y, width, height)`,
  `dropdown_add_item(control, text)`, `dropdown_delete_item(control, index)`,
  `dropdown_clear(control)`, `dropdown_count(control)`,
  `dropdown_selection(control)`, and `dropdown_select(control, index)` -
  manage a non-editable combo box. Selection indices are zero-based; `-1`
  means no selection, and `dropdown_add_item` returns the inserted index or a
  negative Win32 error result. Deleting a missing index returns `false`;
  `dropdown_clear` removes every item. `winABS.CBN_SELCHANGE` names its
  `WM_COMMAND` selection-change notification;
- `winABS::create_list_box(parent, x, y, width, height)`,
  `list_box_add_item(control, text)`, `list_box_delete_item(control, index)`,
  `list_box_clear(control)`, `list_box_count(control)`,
  `list_box_selection(control)`, and `list_box_select(control, index)` -
  manage a single-selection list box. Indices are zero-based, `-1` clears the
  selection, and `winABS.LBN_SELCHANGE` names its selection notification;
- `winABS::command_identifier(event)`, `command_notification(event)`,
  `command_source_address(event)`, `command_from(event, control)`, and
  `command_matches(event, control, notification)` - decode a queued
  `WM_COMMAND` event and compare its source address with an opaque control
  identity. `is_menu_command(event, id)` recognizes menu commands without
  requiring application code to split the packed `wParam` fields.
  `is_accelerator_command(event, id)` recognizes keyboard accelerators (high
  word `1`, null source), keeping them distinct from menu and control events.
  See the [WM_COMMAND parameter contract](https://learn.microsoft.com/en-us/windows/win32/menurc/wm-command);
- `winABS::client_size(window)` - returns the client width and height as
  `[width, height]`, keeping the native `RECT` layout inside the library;
- `winABS::window_bounds(window)` - returns screen position and outer size as
  `[left, top, width, height]`;
- `winABS::set_bounds(window, x, y, width, height)` - move and resize a window
  without changing its z-order or activating it;
- `winABS::invalidate(window, erase_background)` - schedule `WM_PAINT` for the
  full client area. The rectangle stays inside the wrapper; the next queued
  paint event can redraw current APL state without exposing a native pointer;
- `winABS::focus(control)` and `winABS::set_enabled(control, enabled)` - set
  keyboard focus and toggle input for a window or child control;
- `winABS::set_visible(window, visible)` - show or hide a window and verify
  its resulting visibility;
- `winABS::post_quit(exit_code)` - post `WM_QUIT` to the current thread after
  checking that the exit code fits Win32 `I32`;
- `winABS::release_callback_surface(window)` - destroy a live callback-created
  surface or retire its stale capability after Windows has already destroyed it;
- `winABS::release_callback_menu_surface(window, menu)` - detach and release a
  menu with its callback surface, accounting for Windows destroying an attached
  native menu when its owner window closes;
- `winABS::create_menu()`, `append_menu_item(menu, id, label)`,
  `append_menu_separator(menu)`, and `attach_menu(window, menu)` - build and
  attach a standard top-level menu;
- `winABS::add_menu_item(window, menu, id, label)` - append a command to an
  attached menu and redraw the menu bar, so it can be called from a command
  handler while the event loop is running;
- `winABS::set_menu_item_enabled(window, menu, id, enabled)` and
  `set_menu_item_checked(window, menu, id, checked)` - update a menu command
  by its 16-bit ID and redraw the window menu bar. A missing command returns
  `false`;
- `winABS::detach_menu(window)` and `destroy_menu(menu)` - detach the menu
  before destroying its native handle;
- `winABS::create_accelerator_table(entries)` and
  `destroy_accelerator_table(table)` - create and release a Win32 accelerator
  table from `[virtual_key, command_id, modifiers]` records. Keys and command
  IDs must be in `1..65535`; modifiers may combine `FNOINVERT`, `FSHIFT`,
  `FCONTROL`, and `FALT` by addition. The wrapper packs the Win32
  [ACCEL structure](https://learn.microsoft.com/en-us/windows/desktop/api/winuser/ns-winuser-accel)
  with `key` at byte 2 and `cmd` at byte 4, and passes a registered memory
  descriptor to `CreateAcceleratorTableW`;
- `winABS::open_file_dialog(owner, title, filter, initial_dir, default_ext)`
  and `winABS::save_file_dialog(...)` - return `[selected, path, error_code]`;
  `default_ext` supplies the extension used when the user omits one;
  `filter` uses NUL-separated description/pattern pairs, with the final extra
  NUL added by the wrapper. Cancellation returns `selected == false` and
  `error_code == 0`;
- `winABS::set_text(control, text)` - updates a window or control caption;
- `winABS::get_text(control)` - reads ordinary text into an APL string while
  preserving its runtime secrecy; password-style edit controls return an empty
  string instead of exposing their contents;
- `winABS::rich_edit_get_text(control)` - reads all text from a RichEdit control
  using its reported UTF-16 length to size the temporary buffer. The call is
  bounded by Win32's `GETTEXTEX.cb` byte limit and available memory; password
  controls return an empty string;
- `winABS::rich_edit_get_range_text(control, first, finish)` - reads the
  half-open UTF-16 range `[first, finish)` from a RichEdit control. A call is
  limited to 1,048,576 UTF-16 code units, so callers can request bounded slices
  instead of allocating a second copy of the entire document. `finish` may
  extend past the current document; only available text is returned. Password
  controls return an empty string;
- `winABS::edit_set_selection(control, first, last)`,
  `edit_get_selection(control)`,
  `edit_replace_selection(control, text, can_undo)`, `edit_select_all`,
  `edit_undo`, `edit_can_undo`, `edit_can_redo`, `edit_redo`,
  `edit_clear_history`, `edit_cut`, `edit_copy`, `edit_paste`, and `edit_clear` - operate
  on built-in edit controls. Selection offsets count UTF-16 code units;
  `last = -1` means the end of the text. Clipboard commands report whether the
  message was sent to a live window, not whether the clipboard changed;
  `edit_clear_history` empties both undo and redo buffers;
- `winABS::edit_line_count(control)`,
  `edit_first_visible_line(control)`, and `edit_scroll_lines(control, lines)` -
  query logical/display lines and scroll a multiline Edit or RichEdit control.
  Visible-line indices are zero-based; RichEdit line counts include soft wraps;
- `winABS::edit_line_from_char(control, position)`,
  `edit_line_index(control, line)`, and `edit_line_length(control, position)` -
  query the line mapping maintained by Edit or RichEdit. Offsets and lengths
  count UTF-16 code units; returned line numbers are zero-based;
- `winABS::edit_position_from_char(control, position)` returns
  `[zero_based_line, zero_based_column]`; `edit_caret_position(control)` maps
  the active selection end to the same pair. These let an editor update a
  line/column status display without rescanning the document;
- `winABS::rich_edit_set_text_color(control, first, last, color)`,
  `rich_edit_set_background_color(control, first, last, color)`,
  `rich_edit_set_bold(control, first, last, enabled)`,
  `rich_edit_set_italic(control, first, last, enabled)`,
  `rich_edit_set_underline(control, first, last, enabled)`, and
  `rich_edit_set_font(control, first, last, face, points)` - format a RichEdit
  range without leaving the user's selection changed. Font faces are limited to
  31 UTF-16 code units; `last = -1` means through the end of the document;
- `winABS::rich_edit_get_event_mask(control)` and
  `rich_edit_set_event_mask(control, mask)` - inspect or replace the RichEdit
  notification mask. `EM_SETEVENTMASK` returns the previous mask; set
  `windows.ENM_CHANGE` to receive text-change notifications through `WM_COMMAND`,
  or `windows.ENM_SELCHANGE` to receive selection changes through `WM_NOTIFY`;
- `winABS::rich_edit_selection_change(event)` - decode the copied
  `WM_NOTIFY`/`EN_SELCHANGE` event as `[control_hwnd, control_id, start, finish,
  selection_type]`;
- `winABS::rich_edit_find_text(control, text, start, finish, match_case,
  whole_word)` - searches forward and returns `[start, end]` in UTF-16 code
  units, or `NONE`; `finish = -1` searches to the end;
- `winABS::rich_edit_replace_all(control, search_text, replacement,
  match_case, whole_word)` - replaces forward, non-overlapping matches through
  the end of the document and returns `[complete, replacement_count]`. An empty
  search term is rejected. The search resumes after inserted UTF-16 units, so a
  replacement containing the search term is not repeatedly replaced. On a
  native or allocation failure, `complete` is false and the count reports any
  replacements already made; those earlier edits are not rolled back;
- `winABS::show(window)` and `winABS::destroy(window)`;
- `winABS::wait_until_closed(window)` - dispatches the ordinary User32 queue
  until a bootstrap surface is closed with its title-bar button;
- `winABS::wait_callback(callback)` - blocks for a message and returns
  `[1, [hwnd, message, wparam, lparam]]`; returns `[0, NONE]` on `WM_QUIT` and
  `[-1, NONE]` on a `GetMessageW` failure;
- `winABS::wait_callback_accelerated(callback, window, table)` - the same
  blocking event step, but runs `TranslateAcceleratorW` before ordinary message
  dispatch. A translated shortcut arrives in APL as a `WM_COMMAND` event;
- `winABS::wait_callback_timeout(callback, milliseconds)` - finite wait using
  `PeekMessageW` and `MsgWaitForMultipleObjectsEx` from the DLL layer. It
  returns `[1, event]`, `[2, NONE]` on timeout, `[0, NONE]` on `WM_QUIT`, or
  `[-1, error]` on failure; no Rust message-pump builtin is needed;
- `winABS::set_timer(window, id, milliseconds)` and `kill_timer(window, id)`
  - create/reset or stop a window-owned timer. The interval must be positive
  and at most `2147483647` ms; Win32 clamps values below its minimum. Expiry
  arrives as `windows.WM_TIMER` with the ID in `wparam`;
- `winABS::is_timer_event(event, window, id)` - identify a timer callback for
  a particular window and ID. It compares the queued raw HWND with the live
  registered window descriptor; a different window cannot claim the event.
  `KillTimer` does not remove a `WM_TIMER` already queued by Windows.
  See [windows_timer.apl](../examples/windows_timer.apl);
- `winABS::mouse_position(event)` decodes signed client coordinates from mouse
  events; `winABS::key_code(event)` extracts the key or character code from
  keyboard events. Both return `NONE` for unrelated messages;
- `winABS::mouse_button(event)` decodes left, middle, and right button events
  as `["left" | "middle" | "right", pressed]`, or returns `NONE` for other
  messages;
- `winABS::mouse_wheel_delta(event)` returns the signed high-word delta for
  `WM_MOUSEWHEEL` and `WM_MOUSEHWHEEL`; one standard wheel notch is 120 units.
  It returns `NONE` for unrelated messages. Wheel-event `lparam` coordinates
  are screen coordinates, unlike the client coordinates returned by
  `mouse_position`;
- `winABS::mouse_wheel_position(window, event)` converts wheel-event screen
  coordinates to the given window's client coordinates and returns `[x, y]`;
  invalid windows or unrelated events return `NONE`;
- `winABS::capture_mouse(window)` captures pointer input for the current
  thread's window during drags and verifies the resulting owner;
  `winABS::release_mouse_capture(window)` releases capture only when that
  window still owns it. Call the latter on button-up and on cancellation paths.
  `WM_CAPTURECHANGED` is queued when Windows transfers capture; its pointer
  value is cleared from `lparam` before APL receives the event;
- `winABS::rgb(red, green, blue)` - a Win32 `COLORREF` value;
- `winABS::paint_backbuffer_text(window, width, height, background, x, y,
  text, color)` - draws one UTF-16 string over a solid backbuffer, then presents
  it with one `BitBlt`;
- `winABS::paint_backbuffer_color(window, width, height, color)` - fill and
  present through a compatible memory DC;
- `winABS::paint_backbuffer_cross(window, width, height, background, color)`
  - a minimal visible drawing proof using the same backbuffer path.
- `winABS::paint_backbuffer_rectangles(window, width, height, background, rectangles)`
  - paints `[x, y, width, height, COLORREF]` records in one backbuffer pass.
- `winABS::paint_backbuffer_lines(window, width, height, background, lines)`
  - paints `[x1, y1, x2, y2, COLORREF, pen_width]` records in one backbuffer
  pass. Coordinates outside the surface are clipped; widths are limited to 1–64.

`winABS::paint_backbuffer_ellipses(window, width, height, background, ellipses)`
paints `[left, top, right, bottom, fill_COLORREF, outline_COLORREF, pen_width]`
records into one backbuffer and presents them with one `BitBlt`. Bounds must be
signed 32-bit coordinates with `right > left` and `bottom > top`; colors must
fit `COLORREF`, and outline widths are limited to 1–64. Invalid records fail
before their values reach GDI.

`winABS::paint_gfx_frame(window, frame)` accepts the command buffer returned by
`gfx::frame` and performs the same validation and one-pass presentation without
requiring callers to split commands into separate rectangle, line, or ellipse
lists.

`winABS::paint_backbuffer_polygons(window, width, height, background, polygons)`
paints `[fill_COLORREF, outline_COLORREF, pen_width, [[x, y], ...]]` records
in one backbuffer pass. Each polygon has 3–4096 signed 32-bit points; a call
accepts at most 256 polygons, and outline widths are limited to 1–64. The
wrapper validates every record before creating GDI resources, packs points
into one bounded temporary Win32 `POINT` buffer, reuses it for each shape, and
releases it when the call returns. It exposes no native pointer or structure
layout.

Every temporary DC, bitmap, brush, and pen is reselected/deleted before return, and
the corresponding opaque capabilities are retired after successful release.
The fill helper uses `CreateSolidBrush` plus `PatBlt`, so the number of foreign
calls is fixed rather than proportional to the number of pixels.

```apl
include >> winABS

AVInt std::main() {
  VTime surface = winABS::create_surface("APL backbuffer", 480, 320)
  if surface == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  winABS::show(surface)
  winABS::paint_backbuffer_cross(
    surface, 480, 320,
    winABS::rgb(18, 24, 38),
    winABS::rgb(50, 170, 255))
  winABS::sleep(5000)
  winABS::destroy(surface)
  return 0
}
```

The full source is [windows_backbuffer.apl](../examples/windows_backbuffer.apl).
It passes `apl --check`, `apl run`, and `apl compile-native`; the produced
native executable has also been run successfully on Windows.

[windows_wait_until_closed.apl](../examples/windows_wait_until_closed.apl)
uses the same bootstrap `STATIC` surface but keeps it alive through
`GetMessageW`/`DispatchMessageW` until the user closes it. `winABS` owns the
temporary 64-bit `MSG` buffer, so application code never needs to construct a
Win32 structure just to run this first message loop.

[windows_callback_backbuffer.apl](../examples/windows_callback_backbuffer.apl)
registers an APL-owned window class, receives queued window-procedure events,
and redraws its backbuffer whenever `WM_PAINT` arrives. The callback delegates
to `DefWindowProcW` before returning to Windows; the APL event loop handles the
copied message only after native dispatch has completed. On `WM_DESTROY`, the
example posts `WM_QUIT` and releases the class and callback capabilities.

[windows_backbuffer_text.apl](../examples/windows_backbuffer_text.apl) follows
the same redraw path and renders a UTF-16 label over a solid backbuffer using
`winABS::paint_backbuffer_text`.

[windows_edit_text.apl](../examples/windows_edit_text.apl) creates an edit
control and a button. It identifies the button's `WM_COMMAND` notification by
the source HWND, reads the current RichEdit contents with
`winABS::rich_edit_get_text`, and shows the resulting APL string.

[windows_edit_commands.apl](../examples/windows_edit_commands.apl) demonstrates
selection, replacement, undo, and clipboard commands on a RichEdit control.
`winABS::create_rich_edit` loads `Msftedit.dll` on first use and keeps it loaded
for the process lifetime. `rich_edit_get_text` asks RichEdit for the document
length before allocating a UTF-16 buffer; the whole document is returned in one
call, so documents larger than Win32's `GETTEXTEX.cb` byte limit are not
supported. Character color and bold ranges use `CHARFORMAT2W`. The range
offsets are UTF-16 code units, matching RichEdit's messages.

[windows_rich_edit_ranges.apl](../examples/windows_rich_edit_ranges.apl) reads
a RichEdit document in bounded ranges. Range boundaries are UTF-16 code-unit
offsets; a range that cuts through a surrogate pair is decoded with the same
U+FFFD replacement policy as other malformed UTF-16 input.

[windows_rich_edit_selection.apl](../examples/windows_rich_edit_selection.apl)
enables `ENM_SELCHANGE` and updates a status label from the copied selection
range, without dereferencing Win32's temporary notification pointer in APL.

[windows_rich_edit_position.apl](../examples/windows_rich_edit_position.apl)
uses selection notifications to display one-based line and column numbers
while the underlying offsets remain UTF-16 code units.

[windows_rich_edit_format.apl](../examples/windows_rich_edit_format.apl)
sets a monospace face, then applies color and bold styles to selected ranges
without moving the caret.

[windows_rich_edit_change.apl](../examples/windows_rich_edit_change.apl)
enables `ENM_CHANGE` and updates a line counter from RichEdit text-change
notifications.

[windows_rich_edit_find.apl](../examples/windows_rich_edit_find.apl) searches a
RichEdit range and selects the returned UTF-16 match range.

[windows_rich_edit_replace_all.apl](../examples/windows_rich_edit_replace_all.apl)
replaces all whole-word matches and reports the replacement count in a status
label.

[windows_controls.apl](../examples/windows_controls.apl) puts the convenience
controls together: a multiline editor, a read-only output area, focus on the
editor, and a button which copies edited text into the output area.

[windows_config.apl](../examples/windows_config.apl) builds a managed window
and label by editing APL configuration objects field by field.

[windows_menu.apl](../examples/windows_menu.apl) builds and attaches a menu,
handles its `WM_COMMAND` IDs, and explicitly detaches and destroys the menu
when the window closes.

[windows_menu_state.apl](../examples/windows_menu_state.apl) enables a menu
item from one command branch and toggles its check mark from another.

[windows_process_timeout.apl](../examples/windows_process_timeout.apl) polls an
asynchronous child process while periodically dispatching Windows messages
through `winABS::wait_callback_timeout`.

[windows_accelerators.apl](../examples/windows_accelerators.apl) translates F5
and Ctrl+S into `WM_COMMAND` events while a child control owns keyboard focus.

[windows_mouse_coordinates.apl](../examples/windows_mouse_coordinates.apl)
shows signed client coordinates from `WM_LBUTTONDOWN` using
`winABS::mouse_position`.

[windows_mouse_wheel.apl](../examples/windows_mouse_wheel.apl) reports signed
vertical and horizontal wheel deltas from captured window messages.

[windows_file_dialog.apl](../examples/windows_file_dialog.apl) shows both the
high-level Open and Save dialogs. Its filter uses embedded NUL separators,
the Save dialog defaults to `.apl`, and results distinguish selection,
cancellation, and a common-dialog error.

`wait_until_closed` returns `0` after window destruction or `WM_QUIT`, and
`-1` for a null window or a `GetMessageW` failure. Destruction retires the APL
handle. `WM_QUIT` only stops dispatch: a still-live window remains the caller's
responsibility to destroy. Forged or already-retired handles are runtime
errors. The helper dispatches the calling thread's queue and is currently
intended for a single bootstrap surface on that thread.

Drawing helpers present one frame. On a bootstrap `STATIC` surface, restoring
or resizing can erase it until the application redraws. A callback-backed
custom class can instead redraw from its queued `WM_PAINT` event, as shown in
the example. Child controls on such a window send queued `WM_COMMAND` messages;
their `lparam` is an opaque integer address and must only be compared with
known control handles, never dereferenced. Text reads copy native text into a
temporary tracked buffer, decode UTF-16 surrogate pairs, replace malformed
pairs with U+FFFD, and release the buffer before return. The public `get_text`
returns an empty string when `EM_GETPASSWORDCHAR` reports password masking;
otherwise it preserves the runtime secrecy of the returned text.

The loop handles the three documented `GetMessageW` outcomes separately;
`TranslateMessage` returning zero is ordinary untranslated-message behavior.
See [GetMessageW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmessagew)
and [TranslateMessage](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-translatemessage).

[windows_rectangles.apl](../examples/windows_rectangles.apl) is the first
small 2D example. It draws three rectangles in one backbuffer presentation and
also passes portable and native execution on Windows.

[windows_lines.apl](../examples/windows_lines.apl) adds batched line drawing
with separate colors and pen widths, presented through one `BitBlt`.

[windows_ellipses.apl](../examples/windows_ellipses.apl) adds filled ellipses
with independent outline colors and widths, presented in one backbuffer pass.

[windows_polygons.apl](../examples/windows_polygons.apl) adds filled concave and
convex polygons with APL-owned point lists and one backbuffer presentation.

[windows_redraw.apl](../examples/windows_redraw.apl) changes drawing state from
a mouse-click event, invalidates the client area, and redraws from the next
queued `WM_PAINT` event.

[windows_layout.apl](../examples/windows_layout.apl) uses `WM_SIZE`,
`winABS::client_size`, and `winABS::set_bounds` to keep RichEdit source, input,
and output panes fitted to the resized client area.

## Timed accelerator dispatch

`winABS::wait_callback_accelerated_timeout(callback, window, table, milliseconds)`
combines accelerator translation with a finite wait for process polling.
It returns `[1, event]`, `[2, NONE]` on timeout, `[0, NONE]` after consuming
`WM_QUIT`, or `[-1, error_code]`. Zero milliseconds processes at most one posted
message and returns an available callback or timeout. A timeout does not imply
that the thread queue is empty. Each dispatched message is followed by a
deadline check, so a continuously busy queue cannot suppress timeouts forever.
The temporary Win64 `MSG` buffer is released on every return.
The implementation uses [PeekMessageW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-peekmessagew)
and [TranslateAcceleratorW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-translateacceleratorw).

## Build

Build shipped modules in dependency order:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_libraries.ps1
```

For a single local edit, build `windows` before `winABS`:

```powershell
.\target\debug\apl.exe build-lib .\libraries\windows.apl .\build\libraries\windows.aplmod
.\target\debug\apl.exe build-lib .\libraries\winABS.apl .\build\libraries\winABS.aplmod
Copy-Item .\libraries\windows.metadata.toml .\build\libraries\
Copy-Item .\libraries\winABS.metadata.toml .\build\libraries\
```

Keep metadata beside the modules when staging or distributing them. In
particular, `winABS.metadata.toml` declares its transitive dependencies;
copying only `.aplmod` files omits those dependencies during linking.

`build/libraries` is the development artifact directory searched by the local
CLI before legacy source-adjacent modules, so a rebuilt module cannot be
silently masked by an old `.aplmod`.
