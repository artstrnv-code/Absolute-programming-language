include >> windows

AVInt std::main() {
  out kernel32::GetCurrentProcessId()
  kernel32::Sleep(1)
  return 0
}
