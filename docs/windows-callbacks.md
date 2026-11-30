# Synchronous Win32 callbacks

Status: design for the next Windows runtime milestone. The current callback
endpoint queues arguments and returns a fixed result or calls `DefWindowProcW`.
APL consumes the queued event after the native callback returns.

## Required behavior

An APL WNDPROC must be able to compute the return value before Win32 resumes.
The first binding should accept a named, statically checked APL function with
four public machine arguments and a public `I64` result or `NONE`. `NONE` requests the
default window procedure. Binding must work when Win32 invokes WNDPROC during
`CreateWindowExW`, before that call has returned to APL. The same source must
work in `apl run` and in a native EXE.

No APL or Rust panic may unwind across the Win32 ABI. A failed handler must
produce a deterministic fallback and preserve a diagnostic for the APL caller.
Destroying a callback revokes its capability and prevents later dispatch.

`lparam` is often a pointer to data valid only during WNDPROC. A callback may
inspect or change such data only through a message-specific, temporary
capability. The capability expires when WNDPROC returns. An integer address
from a queued event never grants access to the old memory.

## Execution boundary

Win32 windows and their message queue belong to one UI thread. Calls that may
enter WNDPROC, including creation and message dispatch, must run on that
thread. The APL executor handles a callback request while the UI thread waits
for its reply; the UI thread does not directly borrow the VM or native runtime
context. The request carries copied public arguments, callback identity, and
an answer channel. A nested Win32 call from the APL handler returns through
the same UI command queue without blocking callback delivery.

Before waiting for a UI command, the APL executor must finish every borrow of
its raw-memory table and native value stack. The existing
`RawMemoryTable::call(&self, ...)` holds a borrow across the foreign call, and
the current builtin dispatch holds a mutable runtime borrow. Calling an APL
function from the present callback trampoline would therefore alias active
Rust references. The new command boundary must prepare and validate the ABI
arguments, release those borrows, then wait while servicing callback requests.

The APL compiler resolves the named handler to a function slot at link time.
The VM invokes that slot through its normal function path. A native EXE uses
the same slot through a generated callable entry, with arguments and result
passed through the native runtime's value stack on the APL executor thread.
Neither path may hold a DLL procedure or callback registry lock while running
APL code. The runtime keeps the DLL and callback capability alive until every
in-flight request has answered.

## Milestones and checks

1. Split foreign-call validation from invocation and add a UI command queue.
   Verify that a `CreateWindowExW` callback can return synchronously without
   deadlock in VM and native execution.
2. Bind a named APL handler with checked Win64 arguments and result. Verify
   handler calls, `NONE` delegation, nested Win32 calls, and diagnostics.
3. Add temporary typed access for pointer-backed messages, beginning with
   `WM_GETMINMAXINFO`. Verify expiration after return and denial of stale
   reads or writes.
4. Exercise callback destruction and DLL unload during pending work, plus
   cross-thread delivery and finite shutdown, in both execution modes.

The queued callback API remains useful for event notifications that do not
need a synchronous return value.
