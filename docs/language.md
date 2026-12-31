# Implemented Language Surface

This is a compact current reference, not a future-language proposal.

## Source Text

Identifiers use ASCII letters, digits, and `_`; the first character cannot be
a digit. Strings may contain Unicode. `#` starts a comment through the end of
the line. Bidirectional formatting controls are rejected everywhere in source,
including comments and strings: this prevents invisible right-to-left source
rewriting such as RLO (`U+202E`).

APL has no semicolons. A statement ends at a newline or at end of file. Several
statements cannot be placed on one line. A block body starts on the line after
`{`, and its closing `}` is on a later line after the final statement. Newlines
inside unfinished parentheses or brackets continue that expression.

```apl
# This is one statement.
AVInt total = (2 +
  3) * 4
```

Integer literals must fit signed 64-bit range. A Float literal requires digits
on both sides of its decimal point. String escapes are `\n`, `\r`, `\t`, `\0`,
`\\`, and `\"`; an unknown escape is a parse error.

## Executables

An executable declares exactly one entrypoint and returns public `AVInt`:

```apl
AVInt std::main() {
  out "hello\n"
  return 0
}
```

Executable statements belong inside `std::main`; declarations and function
bodies may remain at file scope. Modules do not declare `std::main`.

## Variables

Absolute variables combine a protection family and value type, for example
`AVInt`, `ASVStr`, and `SASVBool`. `VTime` is dynamically typed and scoped.

```apl
AVInt count = 4
ASVStr token = "hidden"
VTime value = std::int("42")
```

`name := expression` declares a new public AV variable. The compiler must
know the expression type at that point. For example, `count := 4` is `AVInt`
and `items := [1, 2]` is a public `List`. An expression with an unknown type,
such as `input`, `NONE`, or a dynamic `VTime`, needs an explicit declaration.
`:=` rejects secret values and cannot request ASV or SASV.

`input` and `secret input` are expressions. Failed dynamic conversions produce
`NONE`; known impossible typed operations are rejected by the checker. Finite
Float-to-Int conversion truncates toward zero. JSON conversion and typed JSON
input validate the complete value and return `NONE` for malformed JSON.

For an explicit target chosen at runtime, use `std::encode(target, value)`.
The target is a public string: `"Int"`, `"Float"`, `"Bool"`, `"Str"`,
`"Bytes"`, `"Json"`, or `"utf8"`. `"utf8"` decodes a `Bytes` value strictly;
invalid UTF-8 returns `NONE`. The result is dynamic `VTime` and keeps the
strongest protection of its arguments.

```apl
VTime raw = std::bytes("APL")
AVStr text = std::encode("Str", raw)
out text                 # APL
VTime number = std::encode("Int", "42")
```

Absolute variables keep their declaration type and protection level. `VTime`
holds a dynamic value and is intended for values whose concrete type is not
known at the declaration site. `List` is declared separately; its effective
protection follows the values placed in it.

`info(name)` reports an absolute variable's declared type and protection into
two existing `AVStr` targets. `std::typeof(expression)` returns the type of the
current value, including `NONE`. The latter result keeps the expression's
effective protection: a secret value's runtime type cannot be printed as AV.

```apl
AVInt value = std::int(NONE)
AVStr declared = ""
AVStr level = ""
declared, level = info(value) # declared is "Int"
out std::typeof(value)        # prints "NONE"
```

`=self=` checks whether a public absolute variable still equals its initial
value:

```apl
AVInt port = 8080
out port =self=   # true
port += 1
out port =self=   # false
```

It is not assignment syntax. The current checker permits it only for AV
absolute variables, not ASV/SASV values, `VTime`, lists, classes, or structs.

## Input

Each plain `input` expression consumes the next numbered input slot. `input
sell` reads the named `-sell` argument and does not advance the numbered slot.
The name is a flag name, not another APL variable:

```apl
AVInt a = input sell
out a
```

On the CLI, flags may be supplied after `--`:

```powershell
.\apl.exe run .\program.apl -- -1 12 -2 "text"
.\apl.exe run .\program.apl -- -sell 1234
```

A compiled executable takes its flags directly: `program.exe -sell 1234`.
The `--` separator belongs to the `apl run` command.

`-1` supplies the first `input`, `-2` the second, and so on. Order on the
command line does not matter, but every flag must have one value and duplicate
flags are rejected. A slot without a flag reads the next line from standard
input. Supplying one slot by flag does not consume a standard-input line.

`secret input` deliberately cannot be supplied by a process argument because
arguments are visible to the operating system and process-inspection tools. It
must come from standard input or Studio's input pane. It may directly
initialize an ASV value; direct AV and SASV targets are rejected.

Typed declarations convert input text to their declared type. A failed
conversion produces `NONE`; it does not silently substitute zero or terminate
the process.

## Expressions And Operators

From lower to higher precedence:

```text
== != > < >= <=
+ -
* / %
**
unary - and not
indexing and slicing
```

`**` is right-associative. An integer exponent preserves the base type; a Float
exponent returns Float, so `81 ** (1.0 / 2)` evaluates to `9`. APL has no
complex-number type: a non-real power, such as `(-4.0) ** 0.5`, returns
`NONE`. Arithmetic and ordered comparisons otherwise require matching
numeric types; APL does not silently widen Int to Float. Chained comparisons
are not syntax.

`and` and `or` deliberately have no source-level precedence contract. Logical
operands containing comparisons or other operations must be grouped with
parentheses, and nested logical combinations must use parentheses to state
their grouping explicitly. Both operands are always evaluated from left to
right, even when the left operand already determines the Boolean result:

```apl
(x < 4) and (y != 0)
((x < 4) and (y != 0)) or (ready)
```

Code must not depend on an implicit choice between `and` and `or`.

Integer overflow and division or remainder by zero are runtime errors.
Assignment operators are `=`, `+=`, `-=`, `*=`, `/=`, and `%=`. Statement-form
`name++` and `name--` add or subtract one.

## Lists, Indexes, And Slices

Lists may contain mixed values and nested lists:

```apl
List values = [1, "two", [3, 4]]
VTime first = values[0]
VTime last = values[^1]
VTime head = values[:2]
VTime reversed = values[::-1]
```

Ordinary indexes start at zero. `^n` explicitly counts from the end, so `^1`
is the last element. A plain negative index is invalid and returns `NONE`; this
avoids accidentally treating a counter that crossed below zero as a valid
lookup. `[^0]` is also missing. The same rule applies to strings and bytes.

Slice bounds accept `^n`: `values[^2:^0]` selects the final two elements, with
`^0` denoting the end boundary. Bounds outside the sequence are clamped, while
plain negative bounds return `NONE`. Negative slice steps remain valid, and a
zero step is a runtime error.

An element literal may explicitly raise its protection:

```apl
List protected = [1:SASV, "public", "hidden":ASV]
```

Protection is checked for the selected element, not for the maximum label of
the whole list. Thus `data[0]` may be public even when another element in
`data` is ASV/SASV; selecting that secret element still makes `out` reject the
expression. `std::get(data, index)` follows the same rule.

Use `std::get(list, index)` to read dynamically. Its optional third argument
is an eager fallback used only when the element is missing; an existing `NONE`
is preserved. `std::add(name, value)` appends, `std::set(name, index, value)`
replaces, `std::del(name, index)` removes and returns an item while shifting
later items left, and `std::pop(name)` removes the final element. `set` and
`del` reject invalid indexes at runtime rather than silently changing nothing.
All mutations require a named mutable target. List aliases retain protection changes;
putting a secret value into a public-looking alias cannot make it public.

## Control Flow

For typed hash tables, numeric and text keys, and reserve values, see
[Dictionaries](dictionaries.md).

Implemented forms include `if`/`else if`/`else`, `match`, bounded `while` with
completion handlers, `pick`, `break`, `continue`, `return`, `stop`, and `fail`.

```apl
while (count < 20) (100) {
  count += 1
} limit {
  out "iteration limit reached\n"
} else {
  out "condition was initially false\n"
}

pick ([1, 2, 3]): current {
  out current
}
```

The second `while` group is an integer expression evaluated once at loop entry;
`-1` is the explicit unbounded form. `else` runs only when the condition is
false before the first iteration. `limit` runs only when a finite counter is
exhausted while the condition is still true. A later false condition and
`break` run neither handler. If both handlers are present, `limit` is written
before `else`.

`match` evaluates its subject once, selects the first matching case, and never
falls through:

```apl
match count {
  case 0, 1 {
    out "small"
  }
  case 2..10 {
    out "bounded"
  }
  case default {
    out "other"
  }
}
```

`..` is an inclusive range. `case default` is optional and must be last.
Duplicate values, empty numeric ranges, and overlapping numeric ranges are
compile errors because they would make all or part of a later pattern
unreachable.
Conditions in ordinary `if` and `while`, the `while` limit, `match` subjects
and patterns, and the source of `pick` must be public. Otherwise, a program
could reveal a secret by choosing whether to print, return, or repeat. Known
secret expressions fail during checking; an `anys` value with a secret runtime
value fails before control transfers in both portable and native execution.

The deliberate exceptions are the red zones
`secret::AUTO_VISIBLE_FLAG(asv_value) { ... }` and
`secret::AUTO_VISIBLE_INT(asv_value, min, max) { ... }`. They may read an `ASV`
value in `if`/`match` conditions and must assign the public sink `VISIBLE` on
every path. The flag sink takes a public Bool. The integer sink takes a public
Int within its inclusive `[min, max]` range. Bounds must be integer literals
known at compile time. Obvious out-of-range literals fail checking; computed
public integers are checked at runtime. Assigning the secret itself, an
arithmetic expression derived from it, output, calls, loops, returns, or other
state is rejected. `SASV` values cannot enter either projection. Read the
result explicitly with `secret::READ_VISIBLE_FLAG(asv_value)` or
`secret::READ_VISIBLE_INT(asv_value)`:

```apl
ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    if token >= 10 {
      VISIBLE = true
    } else {
      VISIBLE = false
    }
  }
  AVBool allowed = secret::READ_VISIBLE_FLAG(token)
  out allowed
  return 0
}
```

A bounded integer result works the same way:

```apl
ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_INT(token, 0, 2) {
    if token >= 10 {
      VISIBLE = 2
    } else {
      VISIBLE = 0
    }
  }
  out secret::READ_VISIBLE_INT(token)
  return 0
}
```

When timing alignment is required, use the explicit `TIMED_IF` form. It must
have an `else` branch; the runtime evaluates all conditions and all branch
bodies in a fixed order, scans the complete condition vector, and only then
selects the first matching public value:

This is not source-level `NOP` padding. The fixed work shape comes from running
all allowed conditions and branch bodies; it does not promise hardware-level
constant time across caches, allocation, FFI, or scheduling.

```apl
secret::AUTO_VISIBLE_FLAG(token) {
  TIMED_IF (token >= 10) {
    VISIBLE = true
  } else {
    VISIBLE = false
  }
}
```

An ordinary `if` or `match` remains a normal branch. APL does not silently
turn it into a constant-time operation.

The projection is explicit state. `secretup(token)` is rejected while a
projection is active; clear it first with
`secret::SET_VISIBLE_NONE(token)`. Clearing does not produce a public value,
and a later `READ_VISIBLE_FLAG` or `READ_VISIBLE_INT` fails until another
red-zone block assigns a new projection. This keeps the transition to `SASV`
visible in review:

```apl
secret::SET_VISIBLE_NONE(token)
secretup(token)
```
Postfix `value++` and `value--` are equivalent to `value += 1` and
`value -= 1`.

## Program Errors

Functions may terminate the entire program with an explicit message and
process code:

```apl
func anys VTime abort() {
  return(ERR=["configuration is invalid"][7])
}
```

The message must be a public `Str`; the code must be a public `Int` that fits
the signed 32-bit process-code boundary. `ERR` propagates through nested calls,
cannot be caught, prevents later statements from running, and is preserved by
portable and native executables. A normal function error that callers should
handle remains an ordinary returned value. APL deliberately has no
`try`/`catch`/`except` exception mechanism.

## Functions And Standard Calls

```apl
func anys Int twice(anys Int value) {
  return value * 2
}
```

Every ordinary function carries an explicit return contract and a contract for
each parameter. Exact contracts use the normal declaration spelling; `anys`
accepts every secrecy level for its stated value type (or `VTime` for the
bootstrap-compatible fully dynamic form):

```apl
func ASVInt combine(AVInt count, ASVInt key) {
  return count + key
}

func anys VTime echo(anys VTime value) {
  return value
}
```

Functions may call themselves directly or indirectly. Every recursive path
therefore needs an explicit terminating case, usually a `return` in an `if`.

An exact parameter contract is verified when the function is invoked. For an
`anys` function, the returned value receives the highest secrecy level of the
actual arguments; this prevents a generic helper from laundering a secret into
an AV result. `std::main` remains the one special declaration form.

Arguments may carry their parameter name as a readability annotation:

```apl
func anys VTime render(anys VTime value, anys Bool looped) {
  return value
}

VTime result = render("frame", looped=true)
```

The annotation does not reorder arguments, create defaults, or change the
runtime ABI. `looped=true` still occupies the second position. The checker
requires the label to match the declared parameter at that position; an
unknown, out-of-order, or unsupported named label is a compile error. Labels
are erased after checking, so portable and native calls behave identically.

Standard callable functions require `std::` in executable source:

```apl
AVInt answer = std::int("42")
```

The standard runtime also provides `std::timer_start()`,
`std::timer_stop()`, and `std::timer_elapsed()`. They use a monotonic clock;
elapsed time is returned as Float seconds. Each runtime instance has one
accumulating timer: starting an active timer or stopping a paused timer is a
runtime error. Pausing and starting again resumes the accumulated duration.

`std::now_utc()` returns a seven-item list in this order: year, month, day,
hour, minute, second, and millisecond. The `datetime` library exposes it as
`datetime::now_utc()`. Its `datetime::now_local()` helper applies the fixed
`datetime.TIMEZONE_OFFSET_MINUTES` constant (zero by default); set that constant
to the desired UTC offset in minutes. This is a fixed offset, not a regional
time zone, and does not apply daylight-saving rules.

The standard runtime provides `std::sha1(Bytes)`, `std::sha256(Bytes)`,
`std::sha512(Bytes)`, and `std::sha3_384(Bytes)`, each returning a digest as
`Bytes` and preserving input protection. SHA-1 is retained for compatibility
and should not be used where collision resistance is required. These hashes
are not password-hashing functions or message-authentication codes.

The `crypto` library wraps these as `crypto::sha1(data)`, `crypto::sha256(data)`,
`crypto::sha512(data)`, and `crypto::sha3_384(data)`, with corresponding
`*_hex` functions returning lowercase hexadecimal strings. The library's current
`crypto::safe_rand_int(min, max)` implementation is temporary and insecure;
it uses the shared monotonic timer and must not be used for security-sensitive
randomness.

`using namespace std` and `nc std, other` open callable lookup when their
namespace constraints pass. Either form permits the shortened entrypoint
`AVInt main()`, which is canonicalized to `AVInt std::main()`.

## Composition

```apl
include >> math
exclude "internal" << math
using namespace std
nc std, math
```

Qualified calls and exported values use `::`, for example
`math::square(6)` and `windows::WM_CLOSE`. `using namespace`
may occur only once. `nc` checks the complete public export sets and rejects
conflicting names before compilation continues.

`exclude` uses the public API name, never the compiler's dotted symbol name:

```apl
include >> math
exclude "sqrt" << math
```

The compiler resolves `sqrt` against the exports of `math`, records its
canonical identity internally, and rejects missing or ambiguous names. An
excluded symbol cannot be called directly or imported through `using
namespace`/`nc`. Reachability linking removes it when no retained library
function depends on it.

### Filesystem

The `fs` library supplies small, explicit file operations. Text reads return a
`Str` or `NONE`; byte reads return `Bytes` or `NONE`. Writes return `Bool`, so
normal OS failures are handled by the caller rather than terminating a program.

```apl
include >> fs

AVStr path = "notes.txt"
fs::write(path, "first line\n")     # create or replace
fs::append(path, "second line\n")   # append
out fs::read(path)

AVBytes icon = fs::read_bytes("icon.bin")
fs::write_bytes("copy.bin", icon)
```

`fs::exists(path)` and `fs::remove(path)` return `Bool`. Paths and file
contents must be public values; filesystem access is an external boundary.

### Typed Shared-Library Imports

APL can import a simple DLL or ELF shared-library filename and then declare the
specific exports it is allowed to call. A `DLLfunc` has no body: the compiler
lowers it through the tracked foreign-function capability boundary rather than
exposing an arbitrary address call.

```apl
include >> "kernel32.dll"

DLLfunc U32 kernel32::GetCurrentProcessId()
DLLfunc Ptr kernel32::GetCurrentProcess()
DLLfunc Void kernel32::Sleep(U32 milliseconds)

AVInt std::main() {
  kernel32::Sleep(1)
  out kernel32::GetCurrentProcessId()
  out kernel32::GetCurrentProcess()
  return 0
}
```

On Linux the same contract accepts versioned `.so` names. The ABI is lowered to
SysV64 automatically:

```apl
include >> "libc.so.6"

DLLfunc Int libc::getpid()
```

The namespace must exactly match the DLL stem (`kernel32.dll` ↔ `kernel32`),
and each imported symbol needs its own declaration. Paths, duplicate DLL
includes, a body after `DLLfunc`, and an undeclared namespace are rejected.
For Linux, `libc.so.6` uses the namespace `libc` under the same rule.
This avoids accidentally turning a string or integer into a free-form foreign
call.

`DLLfunc` accepts legacy public `AVInt`/`AVBool` contracts and exact integer
ABI declarations: `Int`, `I8`, `U8`, `I16`, `U16`, `I32`, `U32`, `I64`, `U64`,
`Ptr`, `Size`, `Bool`, and result-only `Void`. These are valid only in a `DLLfunc`
signature; ordinary APL code still uses `AVInt` and `AVBool`. Integer results
become `AVInt`; a non-null pointer result becomes an opaque `VTime` capability
descriptor (while null remains `0`); ABI `Bool` becomes `AVBool`; and a `Void`
call evaluates to public integer zero if it is used as an expression. `Size` is the
target's unsigned pointer-width value. Arguments are range-checked before the
foreign call. ABI `Bool` arguments are normalized directly (`false` to `0`,
`true` to `1`); this is deliberately separate from `std::int`, which does not
generally turn Boolean text into an integer.

`Ptr` arguments accept a live tracked raw-memory or opaque-handle descriptor,
or `0` for null. A made-up nonzero integer is rejected before it reaches the
foreign function. After the owning API has released a returned OS handle,
`windows::retire(handle)` revokes its APL capability; any later use is a
runtime error. Direct `memory::call` remains capability-only and requires a
registered executable descriptor.

Float, string, aggregate-by-value, and vector ABI signatures remain rejected:
the current raw boundary only implements integer/pointer register calling
conventions. Secret (`ASV`/`SASV`) DLL parameters and returns are also rejected;
a foreign boundary is public until a later explicit security contract says
otherwise.

## Structures

Structures are copied values with typed fields. They require no support
library and have no identity, inheritance, methods, or output hook:

```apl
struct Point {
  AVInt x = 0
  AVInt y = 0
}

struct Rectangle {
  Point origin = Point()
  List labels = []
}

Rectangle first = Rectangle()
Rectangle second = first
first.origin.x = 10
```

Construction is zero-argument and evaluates every field default. Assignment
copies the complete structure record, so changing `first.origin.x` does not
change `second.origin.x`. A `List` field retains normal APL list value/COW
semantics; the structure copy does not recursively duplicate every container
element.

Fields can be read, replaced, or updated with compound assignment. Nested
field assignment rebuilds the affected value path and rebinds the root.
Direct and indirect by-value cycles are rejected because their default value
would be infinite. Direct `out structure` is also rejected; output individual
fields explicitly. Structure surfaces are exported by `.aplmod`, and values
returned through an untyped function are checked against the structure tag at
runtime before entering a typed structure variable.

### Argument Unpacking

A structure may declare one `unpack Arg` map for a call that consumes the
structure as a named argument bundle. The mapping is compile-time only: it
does not create reflection, allocate an intermediate list, or make `$` a
general-purpose spread operator.

```apl
struct message {
  List m = []
  AVStr sep = " "
  AVStr end = "\n"

  unpack Arg {
    end = end
    values = m
    sep = sep
  }
}

message value = message()
value.m = ["hello", "world"]
con::print($value)
```

`$value` is valid only as the sole argument of a call. The compiler resolves
the target function's parameter names, verifies that the map has exactly one
entry for every parameter, and lowers the call to typed field reads in the
target's parameter order. Therefore the order of entries inside `unpack Arg`
does not matter. A target whose module lacks parameter-name metadata cannot be
unpacked; rebuild that `.aplmod` with the current APL compiler.

## Classes

Classes are identity-bearing references backed by the shipped `classes`
module. A source file using class declarations must include it explicitly:

```apl
include >> classes

class Message {
  AVStr text = ""

  func __init__(text) {
    self.text = text
  }

  func value() {
    return self.text
  }

  func __out__() {
    out self.value()
  }
}
```

Every class declares exactly one `__init__`; construction always calls it.
Fields are typed declarations with per-instance values. Assigning an instance
or placing it in `VTime` copies its stable handle, not its fields, so mutations
through an alias affect the same object. `classes::id(value)` returns the
stable identity, `classes::type(value)` returns the concrete class, and
`classes::is_a(value, name)` checks its ancestry.

An instance declaration names its static class and calls a compatible concrete
constructor:

```apl
Message item = Message("hello")
```

`out item` is valid only when the static class provides `__out__`, directly or
through inheritance. The hook owns all formatting and may emit several output
fragments. Field protection is preserved through the object table, so an
ASV/SASV field cannot be exposed by hiding it behind `__out__`.

Inheritance is single and explicit. Replacing an inherited method requires
`override`; accidental replacement is a compile error. Dispatch uses the
concrete instance type even through a base-class variable:

```apl
class LoudMessage {
  class::inheritance "Message"

  func __init__(text) {
    self.text = text
  }

  override func value() {
    return self.text + "!"
  }
}

Message item = LoudMessage("hello")
```

An inherited method can be removed from the derived class explicitly:

```apl
class::exclude "method_name" method >> Message
```

Class names, field names, and method names are simple identifiers. Method
overloading, multiple inheritance, `super`, access modifiers, and static
methods are not part of the current class contract.

A class may inherit a public class exported by an included `.aplmod`. The
linker expands the imported ancestor's dispatch functions with descendants
declared by later modules or by the application, so inherited methods retain
polymorphic calls to newly introduced overrides. Ordinary function duplicates
remain errors; only compiler-owned `aplclass.dispatch.*` functions participate
in this controlled replacement.

## Raw Memory

Raw memory is an explicit library capability:

```apl
include >> raw_memory

AVInt std::main() {
  VTime pointer = memory::malloc(4)
  memory::write(pointer, 1, std::bytes("AB"))
  out std::str(memory::read(pointer, 0, 4))
  memory::mark(pointer)
  memory::free()
  return 0
}
```

`malloc` returns `["APL_PTR_1", id, address, "user"]`; IDs are stable and
never reused. `where(pointer, 0..3)` returns address, ID, source variable name,
or source value respectively. `mark` revokes access, while parameterless
`free` releases all marked owned allocations. `load(address, size,
permissions, abi)` registers borrowed external memory; it is unloaded but
never freed by APL.

`memory::realloc(pointer, size)` resizes a live `malloc` allocation without
changing its tracked ID. Existing bytes are preserved and newly added bytes
are zeroed. Borrowed `load` records and runtime-owned records cannot be
resized.

`memory::write_le(pointer, offset, value, width)` writes the low 1, 2, 4, or
8 bytes of an integer in little-endian order and returns `Bool`. It is intended
for foreign structures and binary formats: a Win32 `DWORD` uses width `4`, and
an x86-64 pointer field uses width `8`. It still requires writable tracked
memory; a raw numeric address never bypasses the memory table.

`@marked`, `@collector`, and `@flee` may precede a function, main, or `while`.
They run on scope exit in that fixed order. A marked loop spans all iterations,
including `continue`, and closes on condition/limit completion, `break`, or a
return leaving the loop. See `raw-memory.md` for descriptor, root, range,
permission, and indirect-call details.

## Output And Strings

`out expression` does not append a newline. Use escapes such as `\n`, `\r`,
`\t`, `\0`, `\\`, and `\"` inside strings. Multiple comma-separated output
values are not an implemented form; use multiple `out` statements.

The `console` module provides `con::print(values, sep, end)` and
`con::wait_in(prompt)`. `values` is a list; each item uses the existing `out`
rendering, with `sep` between items and `end` appended after the list.
`wait_in` prints its prompt followed by a newline and returns one input line.
When `apl run` is attached to a terminal, the native backend shows each prompt
and output immediately and reads input interactively. For redirected input,
`wait_in` consumes one line at a time; if input is exhausted, it terminates the
program with `ERR`, message `input reached EOF`, and code `1`. The checker
rejects secret values passed to either function because they produce public
output.

The `console` module also provides `con::lower(value)`, `con::upper(value)`, and
`con::title(value)`. These preserve spaces; `title` uppercases the first
character after each ASCII space and lowercases the remaining characters in
that word. Case conversion currently covers ASCII, Latin-1, basic Greek, and
basic Cyrillic letters; other code points pass through unchanged.

The module also provides `con::split(value, separator)`, `con::join(values,
separator)`, and `con::contains(value, needle)`. `contains` is the substring
test: it returns whether `needle` occurs in `value`. `split` and `join` use
the corresponding standard string/list operations; splitting with an empty
separator returns `NONE`. Splitting an empty string with a non-empty separator
returns a one-element list containing the empty string: `split("", ",")` is
`[""]`.

`con::replace(value, target, replacement)` replaces non-overlapping matches
from left to right. An empty `target` leaves `value` unchanged.

## Security

Protection downgrades are rejected across ordinary assignments, containers,
function values, conversions, and mutations. `secretup` raises the protection
of an eligible absolute variable. `info` exposes allowed type/protection
metadata. Security primitives remain core language operations. `ASV` values can
publish only the explicit boolean projection described above; `SASV` remains
an opaque runtime-only value with no visible projection. The red-zone name is
deliberately uppercase to make the security boundary stand out in source.
