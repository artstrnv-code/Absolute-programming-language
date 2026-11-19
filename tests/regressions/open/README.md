# Open Regressions

These files intentionally reproduce current bugs and are not passing examples.

| Severity | File | Current bug |
| --- | --- | --- |
| P0 | `p0_class_secret_out.apl` | `out` inside a class `__out__` hook leaks an `ASVStr` field |
| P1 | `p1_missing_semantic_position.apl` | The portable checker reports `unknown variable missing` without the expected `semantic error at 2:3` source position |

Keep each source minimal. A fix is incomplete until the reproduction becomes an
automated test at the narrowest owning layer.

Reproduce from the repository root:

```powershell
cargo run --release -p apl -- check .\tests\regressions\open\p0_class_secret_out.apl
cargo run --release -p apl -- run .\tests\regressions\open\p0_class_secret_out.apl
```

The class reproducer is expected to fail during `check`. Currently it is
accepted and `run` prints the protected field, demonstrating the leak.
