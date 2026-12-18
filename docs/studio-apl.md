# APL Studio written in APL

`tools/apl_studio.apl` is the self-hosted Studio source. It is a real
Win32 application built with the `winABS` library, not a mock or a wrapper
around the Rust editor.

The current Studio includes a RichEdit source editor, Open/Save/Save As,
dirty-document prompts, a live input pane, output pane, resize-aware layout,
Run/Stop, Check, Build, incremental stdout/stderr capture, and explicit
Send/EOF controls for interactive programs. `Ctrl+O`, `Ctrl+S`,
`Ctrl+Shift+S`, `F5`, `F6`, and `F7` are native Win32 accelerators. Check uses
`apl.exe --check`; Build uses the packaged `abs.cmd build` path and reports
the complete command output in the Studio output pane. The Rust Studio
remains the bootstrap fallback; this APL version is the canonical source for
the self-hosted editor.

Build the native binary with the portable Cargo workaround:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\build_apl_studio.ps1
```

By default this writes the canonical `dist\package\apl_studio.exe`, beside
`apl.exe` and the standard `libraries/` directory. Pass `-OutputPath` only when
you intentionally need a separate development copy.

The Rust Studio remains the bootstrap and fallback editor until this APL
version gains the remaining product surface: richer syntax highlighting,
debugging, and a fully self-hosted distribution path.
