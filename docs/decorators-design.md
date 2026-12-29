# Decorators: proposed execution contract

Status: partial implementation. User-defined function and `while` decorators support
`decorator name { ... }`, `@name`, `decor` as the decorated function name, and
`run(decor)`. A standalone `stoprun()` or `stoprun(value)` exits a decorated
function with `NONE` or the supplied value. In a loop decorator it exits that
loop's decorator scope; a loop has no value to return. The portable linked VM
and generated native executable pass the trace, loop, and stoprun examples.
The parser and binary IR preserve decorator declarations and applications.
`.aplmod` metadata preserves definitions for import; an included module can
supply `@name`, and `exclude "name" << module` removes it from scope.

Still to implement: resumable `runstep(decor)`, structured step
events, runtime
event subscriptions, and moving the three memory decorators into declarations
in `raw_memory`. The current function lowering is the first execution path;
its wrapper does not yet provide the complete control-flow contract below.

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

A decorator applies only to a function or a `while` scope. `decor` is an opaque
handle to that invocation, rendered as the target's name for output. It cannot
be assigned or passed to ordinary APL functions. `run(decor)` executes the
target and yields its result. A decorated function still obeys its declared
return contract. A loop decorator spans the whole loop, including all
iterations. `continue` stays inside that scope; `break` and a surrounding
`return` leave it.

Decorator locals are created once per decorated invocation. A decorator may
call `run(decor)` or drive that invocation with repeated `runstep(decor)` calls
inside an explicit loop. The default
return-value behavior, multiple `run` calls, and error unwinding still need
explicit decisions before implementation.

## Stepping

`runstep(decor)` advances one semantic action and returns a public event record,
not an English description string. The planned fields are `kind`, `name`, and
`depth`. An `if` step evaluates its condition and selects one branch; statements
in that branch are subsequent steps. A call step enters the callee and reports
the call before executing its body, allowing the decorator to stop it before
the next step. A function call inside an `if` remains separately observable.

Stepping is opt-in. The ordinary `run(decor)` path must not pay per-statement
instrumentation cost. Event records must not expose secret values or make the
chosen branch of an approved secret red zone visible to ordinary code.

`stoprun()` terminates the decorated execution with `NONE`.
`stoprun(value)` terminates it with the supplied value. The current function
lowering returns that result directly from the wrapper. A loop has no return
contract: `stoprun` exits the decorated loop scope and execution resumes after
the loop. A richer stopped-result protocol for `runstep` remains to be built;
its design must allow the decorator to inspect the result without accidentally
executing the target again.

## Runtime events and existing memory decorators

The general decorator system should also support subscription to selected
runtime events. `memory::malloc` emits an allocation event directly from the
raw-memory table, including allocations in nested calls. `@marked` can then
track allocations without stepping every statement. `@collector` and `@flee`
use scope-exit effects. Their definitions move into `raw_memory`; the parser
must resolve decorator names rather than hard-code those three spellings.

The existing no-escape check for `@marked` remains a compiler effect. Ordinary
APL enter/exit statements cannot prove that a pointer will not escape.
Combining memory effects retains the current exit order: marked, collector,
flee. Any implementation must preserve the tested portable/host behavior and
reject unknown, duplicate, or wrongly placed decorators.

## Implementation boundary

The self-hosted parser represents applications as `NODE_ATTRIBUTED`, then
`std/raw_memory.apl` lowers them. Both parsers now preserve user decorator
declarations and applications. Imported definitions travel in optional module
metadata. A resumable runtime protocol for `runstep` and parity across all
execution paths remain.
No source program should silently lose a decorator during this transition.
