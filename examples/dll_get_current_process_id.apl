# A typed import is only valid after its source DLL is included.
include >> "kernel32.dll"

DLLfunc AVInt kernel32::GetCurrentProcessId()

AVInt std::main() {
  out kernel32::GetCurrentProcessId()
  return 0
}
