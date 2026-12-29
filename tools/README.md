# Tools

- `build_studio.ps1` builds the canonical Studio, CLI, and libraries under
  `dist/package/`. Its internal Cargo output lives under the ignored
  `build/studio-target/`, not the developer `target/release/` directory.
- `build_libraries.ps1` compiles every canonical `libraries/*.apl` source into
  ignored `build/libraries/*.aplmod` files by default. Developer CLI and Studio
  builds discover this generated workspace directory automatically. Module
  dependencies are resolved through a clean compiler staging directory instead
  of source-adjacent or previously generated artifacts. The staging directory
  defaults to a unique temporary directory and can be overridden with
  `-CompilerDirectory`. The script exercises the same `apl build-lib` command
  exposed to library authors. Pass `-Library winABS` to rebuild one library and
  its transitive dependency closure.
- `build_release.ps1` creates the complete `dist/package/` payload, portable
  Windows ZIP, and SHA-256 checksum, after verifying the staged payload.
- `build_installer.ps1` builds the Inno Setup installer from that payload.
- `verify_package.ps1` validates the portable tree and exercises its packaged
  CLI. Add `-NativeSmoke` to compile and run a standalone EXE through the
  packaged offline native runtime.
- `verify_repository.ps1` rejects tracked build products, source-tree backup
  files, broken local documentation links, missing library dependencies, and
  unregistered open regression cases.
- `run_corpus.ps1` runs the cases in `tests/corpus.json` through one selected
  APL CLI and compares exit codes and output contracts. Pass `-CompareCli`
  with a second executable to run a host/portable differential gate; both
  binaries must satisfy the manifest and must produce the same exit/stdout.
- `test_linux.sh` runs the full CLI acceptance suite against the Linux ELF
  target and checks an existing Linux package; set
  `APL_LINUX_REBUILD_PACKAGE=1` to rebuild the package as part of the gate.
- `clean_workspace.ps1` removes only ignored, reproducible `build/`, `target/`,
  and the temporary PowerShell GUI source.
- `legacy/` contains the old PowerShell GUI, batch wrappers, and one-off
  historical scripts. They must not be used as normal project tooling.
