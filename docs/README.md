# Documentation

The active documentation is deliberately split by responsibility:

- `getting-started.md` - build the current package and run a first portable or
  native program.
- `status.md` - what is implemented, partial, broken, or only planned.
- `language.md` - concise reference for the implemented language surface.
- `architecture.md` - current compiler and runtime paths.
- `studio.md` - editor, build, and debugger controls and implementation limits.
- `installation.md` - portable releases, Windows installer, and library lookup.
- `raw-memory.md` - implemented tracked-memory contract and runtime limits.
- `dictionaries.md` - typed hash tables, key lookup, reserves, and protection.
- `windows.md` - current Windows DLL, Win64 ABI, and capability contract.
- `windows-callbacks.md` - synchronous Win32 callback runtime design.
- `threads.md` - experimental host-backed virtual trains, stations, graph,
  guards, ownership, and join/cancellation model.
- `net.md` - raw TCP/TLS/UDP networking contract, host backend, and security boundary.
- `linux.md` - the minimal x86_64 Linux ELF target and Ubuntu build/run path.
- `project_metadata.md` - `proj.meta.toml`, deterministic static-resource
  bundles, and the `resource` library.
- `apd.md` - typed `.apd` data files, compile-time overlays, and runtime readers.
- `httpA.md` - minimal HTTP/1.1 text client layered over `net`.
- `wssA.md` - minimal WebSocket upgrade/framing layer over `net`; TLS is not
  implemented yet.
- `edge-case-generator-spec.md` - technical machine contract for generated tests.
- `roadmap.md` - accepted and exploratory future design.
- `manual/` - official Russian user guide, written as sequential chapters.
- `history/` - preserved bootstrap-era journals; not normative.

`APL_CONTEXT.md` at the repository root is the short development handoff.

Documentation rule: never describe a designed feature as implemented. Use one
of these labels when status is not obvious: `implemented`, `partial`, `broken`,
or `planned`.
