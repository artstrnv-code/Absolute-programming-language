# Examples

This directory contains small programs intended for APL users. Compiler and VM
development programs live under `tests/apl/`; pre-entrypoint examples are kept
under `legacy/`.

## Programs

- `std_main.apl` - minimal executable with `AVInt std::main()`.
- `nc_math.apl` - conflict-checked namespace import.
- `con_io.apl` - console output and prompted input.
- `bitops_demo.apl` - signed 64-bit bit operations.
- `datetime_demo.apl` - Gregorian calendar calculations and current UTC time.
- `random_demo.apl` - deterministic pseudo-random operations.
- `timer_demo.apl` - Rust-backed monotonic timing.
- `classes_demo.apl` - identity, fields, inheritance, override, and output hooks.
- `raw_memory_demo.apl` - tracked bytes, stable identity, and two-phase release.
- `windows_window.apl` - default Win32 window creation and message dispatch.
- `paint_event.apl` - queued `WM_PAINT` notification and `on_paint` override.
- `windows_font.apl` - RichEdit creation and undo-safe font configuration.
- `windows_process.apl` - hidden child process with captured output and status.
- `windows_interactive_process.apl` - stream multiple input lines to a live child process.
- `windows_process_timeout.apl` - poll a child process while dispatching Windows messages between checks.
- `windows_dialog.apl` - configured native open-file dialog with cancellation.
- `windows_menu.apl` - native menu commands, including adding a command while
  handling another menu event.
- `windows_config.apl` - editable window/control configuration, including
  initial position and Win32 window style.
- `windows_menu_state.apl` - enable and check menu items from APL branches.
- `windows_dropdown.apl` - populate a dropdown and update a label after
  `CBN_SELCHANGE` events.
- `windows_accelerators.apl` - translate F5 and Ctrl+S into window commands.
- `windows_timer.apl` - receive and stop a window-owned `WM_TIMER` in APL.
- `windows_configured_surface.apl` - create a callback window with explicit
  position and Win32 styles through the APL DLL layer.
- `windows_control_config.apl` - configure a child control and its Win32 ID in APL.
- `windows_mouse_coordinates.apl` - decoded button events, click coordinates, and capture during drags.
- `windows_mouse_wheel.apl` - vertical and horizontal wheel deltas.
- `windows_rich_edit_change.apl` - RichEdit change notifications and a live line counter.
- `windows_rich_edit_find.apl` - Unicode RichEdit search with whole-word matching.
- `windows_rich_edit_replace_all.apl` - replace all forward whole-word matches and report the count.
- `windows_rich_edit_ranges.apl` - bounded UTF-16 reads from RichEdit documents.
- `windows_rich_edit_selection.apl` - safe `EN_SELCHANGE` callback data.
- `../tools/apl_studio.apl` - the self-hosted APL Studio editor and runner.
- `linux_hello.apl` - the minimal source used by the Linux ELF target smoke test.
- `windows_rich_edit_position.apl` - convert RichEdit UTF-16 offsets to line and column.
- `windows_lines.apl` - batch colored lines into a single backbuffer presentation.
- `windows_ellipses.apl` - batch filled ellipses with colored outlines into one backbuffer presentation.
- `windows_polygons.apl` - batch filled polygons using scoped POINT buffers.
- `windows_redraw.apl` - invalidate a client area and redraw updated state from `WM_PAINT`.
- `windows_layout.apl` - resize RichEdit source, input, and output panes from `WM_SIZE`.

## Build The Modules

Library sources live in the repository-level `libraries/` directory. Generate
the modules used by these examples with one command:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_libraries.ps1
```

The generated `libraries/*.aplmod` files are ignored by Git. Developer CLI and
Studio binaries discover that workspace directory. Run an example through the
release CLI, for example:

```powershell
.\target\release\apl.exe run .\examples\datetime_demo.apl
```

Local modules beside a project take priority. Installed APL tools also search
their own `libraries/` directory, which is where the Windows package installs
the standard modules.
