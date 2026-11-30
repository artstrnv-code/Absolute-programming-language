include >> windows

AVInt std::main() {
  if windows::available() != true {
    out "Windows API is unavailable\n"
    return 0
  }

  VTime child = windows::run_process("cmd.exe", ["/D", "/S", "/C", "echo APL child process"], "", "")
  out child[1]
  if child[2] != "" {
    out child[2]
  }
  return std::int(child[0])
}
