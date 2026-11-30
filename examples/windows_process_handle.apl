include >> winABS

AVInt std::main() {
  ProcessHandle child = ProcessHandle()
  child.directory = "."
  if child.start("", "cmd.exe /D /C exit 7") != true {
    return(ERR=["CreateProcessW failed"][1])
  }

  VTime wait_status = child.wait(10000)
  if wait_status != windows.WAIT_OBJECT_0 {
    child.close()
    return(ERR=["process did not finish in time"][2])
  }

  out child.exit_code()
  out "\n"
  child.close()
  return 0
}
