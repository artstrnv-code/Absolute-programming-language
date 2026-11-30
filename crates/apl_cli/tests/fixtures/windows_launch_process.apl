include >> winABS

AVInt std::main() {
  ProcessHandle child = ProcessHandle()
  if child.start("", "cmd.exe /D /C exit 7") != true {
    return 1
  }
  out child.pid > 0
  out child.tid > 0
  out child.wait(10000) == windows.WAIT_OBJECT_0
  out child.exit_code() == 7
  out child.close()
  out child.close()
  return 0
}
