# Planned Threads Library

Status: planned design. None of the syntax in this document is implemented or
accepted as final parser syntax.

The Windows low-level module now imports native thread creation, event
signaling, waits, and processor count functions. The
[`windows_thread_primitives.apl`](../examples/windows_thread_primitives.apl)
example checks those imports in both execution modes. A `CALLBACK_THREAD`
endpoint records one native callback and returns a fixed result; it does not
execute APL code concurrently. The virtual-task scheduler and the station
syntax below remain unimplemented.

The `threads` library can begin after minimal worker, parking, and wakeup
primitives work on one supported host; complete Windows and Linux libraries
are not prerequisites. Its scheduler and static ownership checks will require
compiler/runtime primitives, but the user-facing model belongs to the library
rather than to the procedural core of APL.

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

The intended declaration shape is:

```apl
station calculate {
  read x, y
  write z
  links depot0, output
}

thread counter {
  AVInt register = 0
  start depot0
}
```

`start` names a station symbol rather than a string so the compiler can check
the graph. The exact declaration and movement syntax remains open design work.

## Station Ownership

- At most one virtual thread occupies a station at a time.
- Station state persists after a thread leaves and until another admitted
  thread changes it.
- A mutable shared variable belongs to exactly one station in a graph. Listing
  the same variable in another station is a compile-time error.
- `read` grants read access while the train occupies the station. `write`
  grants read and mutation access.
- A reference or alias to station-owned mutable data cannot leave the station.
- Returning, storing in thread state, or otherwise exporting such an alias is
  a compile-time error.
- Thread completion, explicit error termination, and cancellation always
  release an occupied station.

The first version should keep station admission exclusive even when every
declared access is read-only. Shared read admission can be considered later,
after immutable values have a complete language contract.

## Graph And Movement

A thread may move only along declared directed connections. There is no
implicit route that can bypass a station. If no direct connection exists, the
thread must enter every intermediate station on its route, even when it does
not use that station's data.

Passing through still requires exclusive admission. A busy station therefore
blocks both processing and through traffic. An explicit direct connection is
an explicit permission to bypass that barrier. Empty stations are useful as
ordering gates, synchronization points, or depots.

Station queues and directed-edge queues are FIFO. This preserves causal order
for trains leaving one station over the same route and prevents a later train
from overtaking an earlier one at the next station. Ordering across unrelated
incoming routes is not implied.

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

means that the scheduler checks the guard atomically before admission. A false
guard leaves the train parked without occupying the station, allowing another
train to enter and produce the required state.

## Private Thread State

Fields declared by a thread are initialized before its first scheduling and
travel with it across every move and wait. Only that thread may read, write, or
publish them. Another thread cannot address or alias them directly.

Persistent thread fields require concrete types. `VTime` is not permitted as a
thread field because it is a temporary dynamic type, not persistent program
state.

Publication uses an explicit snapshot made by the owner. A snapshot is an
independent immutable value and may then be placed in station state. Primitive
values and copied structures are the initial snapshot candidates. Lists,
classes, pointers, and other identity-bearing or reference-backed values need
an explicit deep-copy, immutable, or ownership-transfer contract before they
can be snapshotted.

## Moving Data

There are only two mutable owners in the model:

- a station owns persistent shared state;
- a virtual thread owns its private traveling state.

Data moves between stations through a train. Direct station-to-station mutation
is not part of the model. The planned operations need to distinguish:

- reading a value only while admitted;
- copying a value while the station retains its copy;
- taking a value so ownership moves from the station to the train;
- putting a value so ownership moves from the train to the destination
  station.

Names such as `copy`, `take`, `put`, and `snapshot` describe the agreed
semantics but are not final syntax. After a take, the source slot is empty.
After a put, the train no longer owns the transferred value. Silent shared
mutable aliases are forbidden.

The failure route for cargo taken from a station remains to be specified. The
design should not silently discard owned cargo when a train fails before
delivery; a depot/error-station policy is the current direction.

## Safety Boundary

Within managed values, the station graph is intended to prevent data races and
blocking native mutex waits by construction. It does not make every schedule
logically correct. Incorrect routes, guards, or message protocols remain
ordinary program errors.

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

