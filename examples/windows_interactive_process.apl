include >> windows

AVInt std::main() {
  if windows::available() != true {
    return(ERR=["windows_interactive_process.apl requires Windows"][1])
  }

  AVStr command = "set /p first=First:& echo FIRST:!first!& set /p second=Second:& echo SECOND:!second!"
  VTime child = windows::start_interactive_process("cmd.exe", ["/D", "/V:ON", "/Q", "/C", command], "")
  if child <= 0 {
    return(ERR=["could not start the child process"][1])
  }

  if windows::write_process_stdin(child, "alpha\n") != true {
    windows::terminate_process(child)
    return(ERR=["could not send the first input line"][1])
  }
  if windows::write_process_stdin(child, "beta\n") != true {
    windows::terminate_process(child)
    return(ERR=["could not send the second input line"][1])
  }
  windows::close_process_stdin(child)

  VTime result = windows::wait_process(child)
  out std::get(result, 1)
  out std::get(result, 2)
  return std::int(std::get(result, 0))
}
