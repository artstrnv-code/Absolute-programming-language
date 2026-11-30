include >> winABS

AVInt std::main() {
  ProcessHandle child = ProcessHandle()
  out child.start_piped("", "apl_missing_process_731942.exe") == false
  out "\n"
  if child.start_piped("", "cmd.exe /D /V:ON /S /C \"set /p value=& echo OUT:!value!& echo ERR:!value! 1>&2& exit /b 7\"") != true {
    return(ERR=["CreateProcessW with pipes failed"][1])
  }
  out child.write_stdin(std::bytes("hello\n")) == 6
  out "\n"
  out child.close_stdin()
  out "\n"
  out child.wait(10000) == windows.WAIT_OBJECT_0
  out "\n"
  out child.exit_code() == 7
  out "\n"
  out child.read_stdout(128) == std::bytes("OUT:hello\r\n")
  out "\n"
  out child.read_stderr(128) == std::bytes("ERR:hello \r\n")
  out "\n"
  out child.close()
  out "\n"
  out child.close()
  return 0
}
