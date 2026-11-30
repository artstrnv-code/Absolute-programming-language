include >> winABS

AVInt std::main() {
  ProcessHandle child = ProcessHandle()
  if child.start_piped("", "cmd.exe /D /C \"for /L %i in (1,1,800) do @(echo OUT:%i & echo ERR:%i 1>&2)\"") != true {
    return(ERR=["piped process failed to start"][1])
  }
  child.close_stdin()
  VTime result = child.collect_output(100000, 10000)
  if result == NONE {
    child.close()
    return(ERR=["process capture failed"][2])
  }
  out result[0] == 0
  out "\n"
  out std::len(result[1]) > 4000
  out "\n"
  out std::len(result[2]) > 4000
  out "\n"
  out child.close()
  out "\n"

  ProcessHandle bounded = ProcessHandle()
  if bounded.start_piped("", "cmd.exe /D /C echo limit") != true {
    return(ERR=["bounded process failed to start"][3])
  }
  bounded.close_stdin()
  out bounded.collect_output(1, 10000) == NONE
  out "\n"
  out bounded.close()
  return 0
}
