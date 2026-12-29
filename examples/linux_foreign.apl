# Linux ELF shared-library import through the typed foreign boundary.
include >> "libc.so.6"

DLLfunc Int libc::getpid()

AVInt std::main() {
  out (libc::getpid() > 0)
  return 0
}
