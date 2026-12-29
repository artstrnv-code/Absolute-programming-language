# APD data files

APD (`.apd`) is APL-shaped data, not executable APL. A file contains typed
declarations and data containers only:

```apl
AVInt retries = 3
ASVStr greeting = "hello"
List levels = [1, 2, 3]

dict limits {
  AVInt low = 1 => 0
  AVInt high = 10 => 20
}
```

`func`, assignments, calls, loops, and other executable statements are
rejected. `SASV` records are rejected until an explicit sealed/encrypted APD
operation exists; the runtime never silently serializes a super-secret value.

## Compile-time overlays

Put a directive at global scope in the APL source:

```apl
data::read("force", "config.apd")

AVInt retries = 1
AVStr title = "default"
```

`force` requires matching declarations in the source and replaces their
initial values. The declaration kind and value type must match exactly, so a
configuration cannot downgrade `ASV` to `AV` or turn an integer into a string.

`soft` leaves matching source declarations alone and adds only APD names that
are absent from the source. Relative paths are resolved from the source file.
The directive is consumed before normal compilation and is never emitted into
the program.

## Runtime readers

For data selected at runtime, use the `data` library:

```apl
include >> data

AVInt std::main() {
  AVInt records = data::count("config.apd")
  VTime first = data::getline(0, "config.apd")
  out records
  out first
  return 0
}
```

`data::getline` returns the parsed value with its declared type and
protection. An out-of-range index returns `NONE`; unreadable or malformed APD
is a runtime error. `data::count` counts logical declaration records, not
blank lines or comments. Both operations require a public path. Runtime paths
follow the process working directory, just like the filesystem library; only
compile-time `data::read` paths are resolved relative to the source file.
