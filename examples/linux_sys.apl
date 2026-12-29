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
  out sys::pid()
  out "\n"
  out sys::hostname()
  out "\n"
  out sys::executable()
  out "\n"
  out sys::temp_dir()
  out "\n"
  out sys::cwd()
  out "\n"
  return 0
}
