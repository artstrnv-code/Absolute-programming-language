# Threads Library

Status: experimental host-backed execution. `station`, `thread`, and `go` are
parsed by both frontends. The Rust runtime now executes APL train bodies
on a bounded worker pool. A false `when` parks its train without occupying a
worker or the destination station. Another train can change that station and
wake the parked train. `apl run`, `apl --check`, and Studio F5 accept standalone programs
made of station, thread, and helper function declarations. For example:

```powershell
apl run examples/threads_producer_consumer.apl
# 42
apl run examples/threads_main.apl
# Starting trains
# 42
apl emit examples/threads_producer_consumer.apl train.aplir
apl run-ir train.aplir
# 42
apl emit-linked examples/threads_main.apl train.apllink
apl run-linked train.apllink
# Starting trains
# 42
apl compile examples/threads_spawn.apl build/threads_spawn
# build/threads_spawn/target/debug/threads_spawn_compiled.exe
abs run examples/threads_main.apl
# Starting trains
# 42
abs build examples/threads_main.apl as elf  # use `as exe` on Windows
# dist/threads_main (Linux) / dist/threads_main.exe (Windows)
```

`emit` stores a portable thread program that `run-ir` can execute.
`emit-linked` stores the linked image; `run-linked` exercises the same
APL-owned VM path used by the bootstrap compiler bridge, without invoking the
Rust train scheduler. Numbered input flags (`-1 value`, `-2 value`, and so on)
work with both `run` and `run-ir` for thread programs.

The scheduler contract is also packaged as `include >> threads`. The module
is intentionally an empty APL source: the `threads::...` names are host
intrinsics and must not be replaced by ordinary wrapper functions. Including
it makes the dependency explicit and lets a portable package carry the same
thread API as the runtime. APL library functions can be imported with
`include >> name` and called with
an explicit namespace, for example `math::sqrt(81)` in
[`threads_math_import.apl`](../examples/threads_math_import.apl). The compiler
loads the packaged APL source and embeds it in the train IR, so `run-ir` does
not need the library directory. Library globals are initialized separately
for each train and for `std::main`; they are not shared station state. DLL
imports and the native assembly compiler are outside this experimental path.
The smallest explicit-module example is
[`threads_library.apl`](../examples/threads_library.apl).
For executable projects, ABS selects the IR host runtime backend automatically
when it sees a `thread` declaration. This produces a standalone EXE through
Cargo; the train body is still executed by the Rust runtime in that EXE.

The standalone execution path accepts an optional `AVInt std::main()` as a
one-time initializer. It runs before any declared train starts, and its
output precedes train output. Main and trains receive separate copies of the
program input; main cannot access station fields directly. Ordinary top-level
statements remain unsupported. `go` inside `if`, `while`, `match`, and
`pick` now saves its active frames while parked. See
[`threads_nested_go.apl`](../examples/threads_nested_go.apl).
`apl build`/`compile` and Studio F7
now compile standalone train programs into an executable that embeds APL IR
and runs the Rust host runtime. The portable package ships the runtime source
and vendored dependencies for offline Cargo builds. The native assembly
compiler still rejects train bodies. A run with no runnable train reports that trains are parked;
it does not wait for a future external event. The host runtime API can call
`TrainSession::set_station_field` on a free station, inspect
`TrainSession::parked_trains`, and resume the session. Output from completed
trains is collected in declaration order.
The host can call `TrainSession::spawn_train` again with the same compiled
plan, including after an earlier instance finishes. Each instance gets fresh
private fields and input. A train can provisionally request another instance
with `threads::spawn("name")`.
The standalone checker rejects reads of fields owned by another station,
writes to `read` fields, impure `when` guards, and guards that use declared
ASV/SASV fields. Runtime checks still guard against values that acquire
protection dynamically.
The checker also rejects control flow that directly reads declared ASV/SASV
train or station fields; runtime checks cover protection acquired later.
Train bodies can call ordinary APL helper functions. Helpers cannot address
station fields directly; a train accesses those fields only while admitted.

The Windows low-level module now imports native thread creation, event
signaling, waits, and processor count functions. The
[`windows_thread_primitives.apl`](../examples/windows_thread_primitives.apl)
example checks those imports in both execution modes. A `CALLBACK_THREAD`
endpoint records one native callback and returns a fixed result; it does not
execute APL code concurrently. The host-independent cooperative scheduler in
[`apl_threads`](../crates/apl_threads/src/lib.rs) now handles station queues,
guarded admission, saved continuations, and atomic cargo moves without
blocking on a waiting train. Its bounded native worker pool runs admitted
trains concurrently at different stations and returns when all remaining
trains are parked. Worker count is capped by station count and available CPU
capacity, so an excessive host request cannot create unbounded native threads.
Each `when` check loads only the private and destination fields named by its
expression; unrelated cargo is not copied while the scheduler checks parked
trains.
When every queued guard at a station is false, the scheduler skips that
station until its state changes or a new train joins the queue.
A host event can update a free station through
`Engine::with_free_station` and resume those trains; an occupied station rejects
that update. The compiler splits a linear train body at each top-level `go`;
the scheduler retains its VM state between segments. Bodies with `go` inside
`if`, `while`, `match`, or `pick` use saved block frames, including local `VTime`
scopes, loop counters, and the current picked item. The route checker validates every possible branch and loop station;
it may require explicit links for paths it cannot prove unreachable.
The scheduler can now create a child train from a running continuation. A
guarded child parks without keeping the parent or a worker occupied. The
provisional APL call is `threads::spawn("worker")`; it names another declared
thread and queues a fresh instance when the caller's current station segment
ends. Every declaration also starts one instance at program launch. The child
gets fresh private fields and the program's original input values. See
[`threads_spawn.apl`](../examples/threads_spawn.apl).
`apl --check` validates private train fields, station-field names, and guard
types before execution. It rejects an unknown literal thread name; computed names are
resolved when the train executes. A secret name is rejected at runtime.
`threads::spawn("worker")` returns a public positive ID for the particular
instance it creates. `threads::join(id)` is a standalone statement in a train
body. It releases the caller's station and worker, then resumes the caller at
that station after the target finishes or is cancelled. An unknown ID fails
the caller; a secret ID is rejected. The join does not consume the target or
transfer its baggage. See [`threads_join.apl`](../examples/threads_join.apl).
In that example, `child` runs once from its declaration and once from `spawn`.
The host can pass that public ID directly to
`TrainSession::cancel_train_handle` and
`TrainSession::recover_cancelled_baggage_handle`. Both select the exact
spawned instance, even when several instances share one thread declaration.
`TrainSession::train_id_for_handle` remains available when the host needs the
internal `TrainId` for diagnostics.
`TrainSession::train_state_for_handle` reads the state of that exact instance,
including after its baggage has been recovered. An unknown ID is an error.
The APL-facing `threads::status(id)` query is available after the matching
standalone `threads::join(id)` statement and returns the public string
`"finished"` or `"cancelled"`. Querying before a completed join is an error;
this prevents a status read from becoming a polling loop that keeps a station
or worker occupied.
`threads::cancel(id)` requests cancellation of that spawned instance. A
parked or queued target is cancelled after the caller's current station
segment. If the target is executing on another worker, the scheduler waits
for that segment to return its station state and private baggage. A later
`join(id)` resumes as it does for other cancelled targets. Cancelling an
already finished or cancelled instance is harmless; an unknown, secret, or
nonpositive ID is an error. The caller does not receive the target's baggage:
recovery is still available through the host API. See
[`threads_cancel.apl`](../examples/threads_cancel.apl).
An admitted train can use the provisional
`threads::recover(id, "private_field", station_field)` after `join(id)` to
move one slot from cancelled baggage into an empty writable field of its
current station. The call is a standalone statement: the caller releases the
station, then resumes there with the transferred value visible. It cannot
recover a running or finished train. Type, secrecy, ownership, and occupancy
checks run before the move; on failure both slots retain their values and the
caller fails, leaving the cancelled baggage available for host recovery.
See [`threads_recover.apl`](../examples/threads_recover.apl).
[`threads_pipeline.apl`](../examples/threads_pipeline.apl) combines a guarded
station, move-only List cargo, and `join`; it runs on one worker and compiles
to an executable through `compile-auto`.
The host can cancel a parked train between worker-pool runs and recover its
private baggage once. `TrainSession::recover_cancelled_baggage` keeps the
private slots owned by the host; `deposit_recovered_slot` moves one slot into
an empty writable field of a free station. A failed deposit preserves both
slots. The APL recovery call above covers one-slot transfer to the current
station; a broader depot/error-station policy remains open.
`TrainSession::run_workers_report` keeps scheduling unrelated trains after a
guard or body failure and returns every error. The host can identify cancelled
instances through `cancelled_train_details`, then recover their baggage once.
The simpler `run_workers` still returns the first error after the pool drains.
`run_thread_program_report_with_arguments` collects output from completed
trains even when another train fails or remains parked. `apl run`, `apl run-ir`,
and generated executables print that output before reporting failures and
parked trains, then exit with a failure status. The compatibility
`run_thread_program_with_arguments` API still returns an error in these cases.
The APL-owned VM initializes persistent station fields, executes train bodies,
and retains stackless continuation frames when `go` suspends inside nested
`if`, `while`, `match`, or `pick` blocks. It performs guarded moves and retries
parked trains after a station update. Native assembly compilation still rejects
thread bodies; `apl build`/`compile-auto` use the portable IR host-runtime
backend for native executables until the scheduler is lowered into APL-owned
native IR.
The complete Rust VM state now satisfies `Send`, including its memory and
Windows hosts. Studio's debug callback also satisfies this bound. The VM can
hold compiled code through a shared `Arc` and run on another worker; ordinary
execution keeps its borrowed program path. Segmented train execution uses the
shared program path.

The worker, parking, and wakeup primitives now work on Windows without a
complete Windows or Linux library. The provisional `threads::take`, `put`,
`clear`, and `spawn` calls expose part of the interface; packaging them as a
normal `threads` library and finalizing the syntax remain future work.
The host scheduler also has a `TrainStep::Join` transition: it releases the
waiter's station and native worker, then requeues the waiter at that station
when the target finishes or is cancelled. The APL form currently waits for a
terminal state without returning a result; train failures are reported by the
run as a whole. A
dependency cycle made only of `join` waits is rejected before the wait is
committed; the host engine cancels the offending train and wakes its waiters.
Other application-level wait cycles can still park trains.
The host `TrainSession::parked_train_details` includes both station admission
and join waits; `join_waits` reports the waiter and target IDs separately.
CLI reports now name the target train for a join wait, so a parked join is
distinguishable from waiting to enter a station.

## Model

APL threads are lightweight virtual tasks, described as trains moving through a
graph of stations. A train carries computation and private state. A station owns
shared state and controls exclusive access to it. A directed connection is the
only permitted transition between two stations.

The implementation should be M:N: many virtual threads run on a small pool of
native worker threads. Waiting for a station parks the virtual thread and its
continuation; it must not block a worker thread. The compiler may lower a
thread to a stackless state machine whose suspension points are station moves,
guarded waits, and supported asynchronous operations.

The current station declaration and proposed thread declaration look like this:

```apl
station depot0 {
  links inbox
}

station inbox {
  read AVInt capacity = 64
  write List messages = []
  links process
}

station process {
}

thread courier {
  AVInt delivered = 0
  List cargo = []
  start depot0
  go inbox when messages != NONE
}
```

`start` names a station symbol; both `start depot0` and the equivalent
`start "depot0"` spelling are accepted. The compiler still resolves the
resulting name against the declared graph, so the quoted form is not a
dynamic route. Fields are declared and initialized inside their owning
`station` or `thread`; `read` and `write` are part of station-field
declarations, not imports of mutable globals. The movement syntax may still
change.

## Execution Lifecycle

Each spawned train receives its own initialized private fields. It begins by
requesting admission to its declared start station; declaring `start` alone
does not give it ownership of that station. The graph and the owner of each
shared field are fixed before execution. Station state is created once for the
graph and persists across visits by different trains.

A train can execute station work only while admitted. At a scheduling point it
is either runnable on a worker, parked for admission or another supported
asynchronous operation, or finished. A parked train retains its continuation
and private fields but does not occupy a worker while it waits. Finishing,
failing, or being cancelled releases any occupied station. The worker itself
then remains available for another runnable train.

Moves are explicit; the scheduler does not guess a next station from graph
order. A train can have only one current station, and no station can have two
current trains. These two rules are runtime invariants as well as compiler
goals. Whether falling off a station body completes the train or is a compile
error remains an interface decision.

## Station Ownership

- At most one virtual thread occupies a station at a time.
- Station state persists after a thread leaves and until another admitted
  thread changes it.
- A mutable shared variable belongs to exactly one station in a graph. Listing
  the same variable in another station is a compile-time error.
- `read` grants read access while the train occupies the station. `write`
  grants read and mutation access.
- Both declarations identify station-owned fields, not copies placed into the
  train. The same field name cannot be declared by two stations, even if both
  declarations are `read`.
- A reference or alias to station-owned mutable data cannot leave the station.
- Returning, storing in thread state, or otherwise exporting such an alias is
  a compile-time error.
- Thread completion, explicit error termination, and cancellation always
  release an occupied station.

The first version should keep station admission exclusive even when every
declared access is read-only. Shared read admission can be considered later,
after immutable values have a complete language contract.

## Station Fields And Train Baggage

A station field is one persistent slot with a declared value type and
initial value. Its declaration appears inside its owning station and is
initialized once for the graph, not once per arriving train. Scalar and
structure fields have explicit secrecy contracts; a `List` retains the
effective protection of its contents. A `read` declaration permits observation
of that field while admitted; `write` also permits mutation and ownership
transfer out of or into the slot.

Neither declaration creates a second copy of the field in a train. A station
field cannot be addressed from the program's ordinary global scope or through
another station. A local declaration in a train body, including a `pick`
item name, cannot reuse any station field name or private train field name;
the checker rejects the program before execution.

A train field is a private slot with its own declared type, initial value, and
protection contract. Each spawned instance initializes its own set of these
slots, including a separately owned initial `List` rather than a shared
mutable default. The slots travel with that instance through moves and
parking; changing the native worker that runs
the train does not create another logical copy. At most one native worker may
execute a particular train at a time. Another train cannot name, borrow, or
mutate these fields, including while their owner is parked.

Being admitted gives a train temporary permission to the current station's
declared fields. It does not change their owner. A view obtained through this
permission expires when the train leaves the station and cannot be stored in
private baggage. To keep data across a move, the train must make a permitted
independent copy or explicitly take ownership. Its own baggage remains
available to its computation and to guards across moves. Publishing baggage
to station state requires an explicit copy or transfer.
At departure the runtime checks nested `List` and `dict` identities in private
slots, local `VTime` values, and saved `pick` frames. If a value still shares
an identity owned by the station, the train fails and releases the station.
Recovery refuses to deposit the affected slot; unrelated private cargo remains
recoverable. A `threads::take` moves the value out of the station first, so its
new private owner can carry it onward.

## Graph And Movement

A thread may move only along declared directed connections. There is no
implicit route that can bypass a station. If no direct connection exists, the
thread must enter every intermediate station on its route, even when it does
not use that station's data.

Passing through still requires exclusive admission. A busy station therefore
blocks both processing and through traffic. An explicit direct connection is
an explicit permission to bypass that barrier. Empty stations are useful as
ordering gates, synchronization points, or depots.

Requests from the same directed edge retain FIFO order. A start station has
the equivalent of a start-edge queue. A destination may receive several edges;
their requests have no promised total order. Among requests whose guards are
currently true on one edge, the oldest eligible request enters first. A train
whose guard is false stays queued without reserving the station, so a later
eligible train may pass it. If the earlier guard becomes true later, its
original queue position still orders it ahead of younger eligible requests on
that edge. This is FIFO for runnable traffic without letting an unready train
block the producer of the data it needs.

A move has the following runtime order:

1. Finish work at the current station.
2. Release the current station.
3. Join the destination queue.
4. Park the virtual thread until admitted.

A train never holds one station while waiting to acquire another. This removes
ordinary hold-and-wait mutex deadlocks. Invalid routes, permanently false
guards, or application-level dependency cycles can still prevent progress and
should be visible to diagnostics and the debugger.

Guarded admission is planned for data dependencies. The illustrative form

```apl
go inbox when message != NONE
```

means that the scheduler checks the guard atomically with admission. A guard
may read only the requesting train's private fields and fields owned by the
destination station. It cannot inspect the station being left or a third
station. A false guard leaves the train parked without occupying a worker or
the station, allowing another train to enter and produce the required state.
After station state changes, the scheduler rechecks parked guards before the
next admission decision; it does not spin on a false guard.
It caches a false result until that destination station changes. Unrelated
trains can finish without repeatedly evaluating the parked guard. A host guard
must depend only on its train baggage and destination station state; an
external mutable value captured by the callback is outside this contract.
If evaluating a guard fails, the scheduler removes only that train from the
queue and reports the error. A failed train body follows the same isolation
rule. The host can take cancelled baggage once through
`Engine::recover_cancelled_baggage`; the provisional APL recovery call is
described above.

For example, train A can enter `inbox`, leave a message, and move out. Train B
may then enter `inbox`, take the message, and carry it to another station.
Train C that only wants to pass through `inbox` still needs admission and waits
while A or B occupies it. A declared direct edge around `inbox` is the only
way for C to bypass that barrier.

## Private Thread State

Fields declared by a thread are initialized before its first scheduling and
travel with it across every move and wait. Only that thread may read, write, or
publish them. Another thread cannot address or alias them directly.

Persistent thread fields require concrete types. `VTime` is not permitted as a
thread field because it is a temporary dynamic type, not persistent program
state. The first baggage types include scalar values, strings and bytes,
structures whose contents satisfy the same rules, and `List` transferred by
ownership. Classes and raw pointers need separate transfer contracts.

A baggage `List` may cross a station boundary as a whole through `take` or
`put`; the source becomes empty and the destination becomes its only mutable
owner. A list containing another list is transferable only if its reachable
contents also satisfy the transfer contract. A list containing a class
reference, raw pointer, or other shared mutable identity is not transferable
under this first contract. The VM now stores lists, strings, and dictionaries
in `Arc` containers; mutation uses copy-on-write, so a cloned value cannot
become a mutable alias on another worker. The experimental APL bridge now moves
List values without copying their contents. It rejects raw memory descriptors
and dictionaries within transferred lists.

Publication uses an explicit snapshot made by the owner. A snapshot is an
independent immutable value and may then be placed in station state. Primitive
values and structures whose transitive fields can be copied independently are
the initial snapshot candidates. Lists, classes, pointers, and other
identity-bearing or reference-backed values need an explicit deep-copy or
immutable contract before they can be snapshotted. The move-only `List`
contract above does not make `copy` or `snapshot` of a list available.

## Moving Data

There are only two mutable owners in the model:

- a station owns persistent shared state;
- a virtual thread owns its private traveling state.

Data moves between stations through a train. Direct station-to-station mutation
is not part of the model. The planned operations need to distinguish:

| Operation | Source | Result | Required permission |
| --- | --- | --- | --- |
| `read` | Current station field | Temporary view; source unchanged | `read` or `write` |
| `copy` | Current station field | Independent value in train baggage; source unchanged | `read` or `write` |
| `take` | Current station field | Owned value in train baggage; station slot becomes empty | `write` |
| `snapshot` | Train baggage | Independent immutable value; baggage unchanged | Owner train |
| `put` | Train baggage | Station slot receives ownership; baggage slot becomes empty | `write` |

The current standalone runtime exposes provisional calls:

```apl
threads::clear(cargo)          # explicitly empty a slot; [] is occupied
threads::copy(cargo, message)  # scalar station field -> private cargo; source unchanged
threads::take(cargo, message)  # station message -> private cargo
go sink
threads::put(cargo, received) # private cargo -> station received
threads::snapshot(cargo, public_field) # scalar private cargo -> station; source unchanged
```

See [`threads_cargo.apl`](../examples/threads_cargo.apl) and
[`threads_copy.apl`](../examples/threads_copy.apl), and
[`threads_snapshot.apl`](../examples/threads_snapshot.apl) for runnable examples.
`copy` accepts a scalar source from a `read` or `write` station field and an
empty, typed private destination. It checks type and secrecy before copying.
The checker requires named slots in `clear`, `copy`, `take`, and `put`, and
verifies the private/station roles before a train starts.
`snapshot` accepts a scalar private source and an empty writable typed station
field. The source remains unchanged; the published value is an independent
immutable scalar. A failed type, secrecy, permission, or occupancy check leaves
both slots unchanged. Lists retain their move-only contract; their deep-copy
rules and the final library syntax remain open. After a take, the source slot is empty.
After a put, the train no longer owns the transferred value. Silent shared
mutable aliases are forbidden.

Each operation must either complete or leave both owners' slots unchanged.
`take` and `put` happen while the train has write permission at the station;
the destination must be empty, and its type and protection requirements are
checked before the source is cleared. A train cannot hold a borrowed view of station state and
then move it as cargo. The value it takes is owned cargo, not a reference back
to the station.

`put` requires an empty destination slot. If the station slot already holds a
value, `put` reports an error and leaves both that value and the train's cargo
untouched. An empty `List` (`[]`) is still an occupied value; `NONE` marks an
empty typed slot. Replacing an occupied field, if needed, must be a separate
explicit operation rather than an accidental effect of `put`.
Thus a field initialized to `[]` cannot receive a `put` until its initial
value has been taken or explicitly cleared.

Copies and snapshots retain the source value's effective AV/ASV/SASV
protection. Transfer changes the owner, not the protection. A `take` leaves an
empty slot with its declared type and protection, so another train cannot read
an old value by arriving later. An attempted read of an empty slot needs an
explicit result such as `NONE`; the exact library API remains to be selected.

When a train fails after a `take`, its owned cargo remains in its cancelled
baggage. The host can recover that baggage once and deposit a transferable
slot into a free station. An admitted APL train can move a slot into its own
station with `threads::recover`; a depot/error-station policy remains to be
specified.

## Locked Execution Contract

The following rules are now part of the thread model, rather than provisional
implementation behaviour:

- A station has one exclusive occupant. A train releases its current station
  before it waits for another station, so it never holds one station while
  acquiring the next one.
- A parked train keeps its continuation and private baggage, but occupies
  neither a native worker nor its destination station. A false guard therefore
  cannot block a later eligible train.
- A `when` guard is evaluated only from the requesting train's private baggage
  and the destination station's fields. It cannot read the station being left,
  a third station, or an external mutable capture.
- Admission and data transfer are atomic from the program's point of view. A
  failed guard, route check, type/secrecy check, or occupied destination leaves
  the involved slots unchanged.
- Station state belongs to the station; private fields and baggage belong to
  exactly one train instance. Implicit aliases, shared mutable references, and
  station-owned views escaping across a move are forbidden.
- `put` never overwrites an occupied destination. An empty list (`[]`) is still
  an occupied value; only an explicit clear/take operation makes a slot empty.
- Each train instance is independent, including its initial private lists and
  dictionaries. A native worker may execute at most one instance at a time;
  changing workers does not copy or duplicate logical state.
- The Rust host uses an M:N worker pool for concurrent admitted trains. The
  APL-owned portable VM is cooperative and sequential, but must preserve the
  same station, guard, ownership, and continuation semantics.

These are semantic invariants for both execution backends and for future
native lowering. Optimisations may change scheduling or representation, but
must not weaken them.

## Unsettled Interface Decisions

The final surface syntax for station work and `copy`/`take`/`put`/`snapshot`
is still open. The joined-train result is currently exposed through
`threads::status(id)`. A depot/error-station recovery policy, arbitration and
starvation policy between unrelated incoming edges, the exact list handoff
representation, and future class/pointer transfer contracts remain
implementation work.

## Safety Boundary

Within managed values, the station graph is intended to prevent data races and
blocking native mutex waits by construction. It does not make every schedule
logically correct. Incorrect routes, guards, or message protocols remain
ordinary program errors.

Admission and route choice are observable through timing and station occupancy.
A `when` guard or `go` decision derived from ASV/SASV data can therefore leak a
protected value even when no `out` prints it. The checker needs an explicit
noninterference rule before those expressions are enabled. The conservative
first version should require public AV control values; any later release of a
secret into scheduling decisions must use an explicit, reviewed contract.

Raw memory, FFI calls, operating-system handles, and external processes can
bypass the managed ownership model. Their libraries must declare a narrower
contract or be treated as unsafe boundaries. Blocking system calls must use
asynchronous OS facilities or a dedicated blocking pool so they cannot stop a
scheduler worker.

## Debugging Direction

APL Studio should eventually show the station graph, current occupants, FIFO
queues, parked trains, guards, and private-state snapshots permitted by the
debug security policy. A useful diagnostic should identify both the wait and
its owner, for example:

```text
thread `parser_14` waits for station `database`
station `database` is occupied by thread `writer_2`
```

