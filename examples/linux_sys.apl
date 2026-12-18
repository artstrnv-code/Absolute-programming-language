include >> sys

AVInt std::main() {
  out sys::os()
  out "\n"
  out sys::arch()
  out "\n"
  out sys::path_separator()
  out "\n"
  out sys::cpu_count()
  out "\n"
  out sys::cwd()
  out "\n"
  return 0
}
