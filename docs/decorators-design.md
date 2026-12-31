# Decorators: execution contract

User-defined function and `while` decorators support `decorator name { ... }`,
`@name`, `decor` as the decorated function name, and `run(decor)`. A standalone
`stoprun()` exits a decorated function with `NONE`; `stoprun(value)` exits it
with the supplied value. In a loop decorator, `stoprun()` exits the loop's
decorator scope; `stoprun(value)` is rejected because loops have no return
value. The portable VM and generated linked host-runtime executable support
`runstep(decor)` for function decorators. `compile-auto` and `abs build` choose
that backend for custom decorators. `build-native` and `compile-native` also
select the linked host-runtime backend for custom decorators when targeting the
current host; cross-target stepper code generation is not implemented yet. The
parser and binary IR preserve decorator declarations and applications.
`.aplmod` metadata preserves definitions for import.

`raw_memory` now declares `marked`, `collector`, and `flee` as decorators.
The compiler recognizes their declared scope effect, coalesces it, and retains
the no-escape check for marked allocations. The same effect works under a
different decorator name when declared in source.

General runtime event subscriptions remain a separate future feature.

## Surface

```apl
decorator trace {
  out "start "
  out decor
  out "\n"
  VTime result = run(decor)
  out "done "
  out decor
  out "\n"
  return result
}

@trace
func anys VTime work() {
  return 7
}
```

A decorator applies only to a function or a `while` scope. `decor` evaluates to
the target's name as a string. `run(decor)` executes the target and yields its
result. A decorated function still obeys its declared
return contract. A loop decorator spans the whole loop, including all
iterations. `continue` stays inside that scope; `break` and a surrounding
`return` leave it.

Decorator locals are created once per decorated invocation. A decorator may
call `run(decor)` or drive that invocation with repeated `runstep(decor)` calls
inside an explicit loop. If the decorator does not return explicitly, its
wrapper returns the result of the last direct `run(decor)` statement, output,
assignment, or declaration, or `NONE` when it never runs the target. Each
`run(decor)` invocation runs the target again.

## Stepping

`runstep(decor)` advances one semantic action and returns a `Dict` with
`kind`, `name`, and `depth`. Its fields inherit the secrecy of the target's
arguments, so step traces from secret calls cannot be printed or used as public
control flow. An `if` step evaluates its condition and selects
one branch; statements in that branch are subsequent steps. A call event is
reported before entering the callee, allowing the decorator to stop before its
body begins. A function call inside an `if` remains separately observable.
Events do not contain argument or local-variable values.

Stepping is opt-in. The ordinary `run(decor)` path must not pay per-statement
instrumentation cost. Event records must not expose secret values or make the
chosen branch of an approved secret red zone visible to ordinary code.

`stoprun()` terminates the decorated function with `NONE`.
`stoprun(value)` terminates it with the supplied value, which must satisfy the
function's return contract. A loop has no return contract: `stoprun()` exits
the decorated loop scope and execution resumes after it. `stoprun(value)` is
rejected for a loop decorator. Both forms reject more than one argument.
Decorator rewriting also descends through `match` and `pick` bodies.

## Runtime events and existing memory decorators

The raw-memory table already tracks `malloc` allocations in an entered marked
scope, including nested calls, without stepping every statement. Decorator
definitions in `raw_memory` use an enter/run/exit shape; the compiler turns
the three known scope policies into one lifetime scope with a fixed exit order.
General subscriptions to other runtime events remain to be designed.

The existing no-escape check for `@marked` remains a compiler effect. Ordinary
APL enter/exit statements cannot prove that a pointer will not escape.
Combining memory effects retains the current exit order: marked, collector,
flee. Any implementation must preserve the tested portable/host behavior and
reject unknown, duplicate, or wrongly placed decorators.

## Implementation boundary

The self-hosted parser represents applications as `NODE_ATTRIBUTED`, then
`std/raw_memory.apl` lowers them. Both parsers preserve user decorator
declarations and applications. Imported definitions travel in optional module
metadata. `compile-auto`, `compile-native`, and `abs build` select the linked
host-runtime backend for custom decorators; `apl run` uses the portable VM.
Cross-target builds with custom decorators still require resumable native
function code generation.
