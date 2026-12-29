# Project Metadata And Static Resources

APL projects may place a `proj.meta.toml` at their root.  The compiler walks
up from the source file, so a source in a subdirectory still uses the same
project manifest.

```toml
[project]
name = "space_game"
version = "0.1.0"
entry = "src/main.apl"

[build]
kind = "exe"
target = "x86_64-pc-windows-msvc"
icon = "assets/space_game.ico"

[resources]
embed = [
  "assets/player.png",
  "assets/title.ogg",
  "shaders/sprite.vert",
]
```

`project`, `build`, and `resources` are build metadata.  `entry`, `kind`, and
`target` are recorded for the next packaging layers; the current native build
uses the command-line target and source path.  `build.icon` is accepted by the
Windows PE resource step.  AppImage staging also accepts the same field when it
points to a `.png` or `.svg`, copying it to the AppDir under the project name
used by the desktop entry.  The older sibling `file.build.toml` Windows icon
configuration remains compatible.

Every `resources.embed` path is relative to the manifest.  Names are converted
to `/` separators; absolute paths, `..`, empty names, and duplicates are
rejected.  The bundle is deterministic: names are sorted and bytes are copied
unchanged.  `proj.meta.toml` itself is included as the reserved logical name
`__apl/project.meta.toml`.

Use the read-only `resource` library in APL:

```apl
include >> resource

AVInt std::main() {
  AVBytes image = resource::read_bytes("assets/player.png")
  if resource::exists("assets/title.ogg") {
    out resource::size("assets/title.ogg")
  }
  return 0
}
```

`resource::read` returns text, `read_bytes` returns bytes, `exists` returns a
boolean, `size` returns the byte count, and `list` lists a directory prefix.
Missing resources return `NONE` (or `false` for `exists`).  Resource names are
read-only logical names; they cannot escape the project root and are never
treated as executable APL code.  `apl run` reads the project files through the
same `resource://` contract, while native builds embed the bundle directly in
the executable and do not need the original asset files at runtime.
