# Compiler Diagnostics

The CLI and Studio use the same source formatter for located parse errors. It
shows the source line, points to the reported token, and suggests a declaration
type when a name is one edit away from a known type. Syntax parsing can collect
independent errors in one block after recovering at a line boundary. The normal
compilation parser still stops on its first error and never passes a recovered
tree to the linker.

The self-hosted semantic checker still reports its first failure. Combining
semantic failures requires a structured list of messages and source spans that
survives class, struct, raw-memory, and DLL lowering. A display-only retry loop
would give misleading cascades and is not used.
