# DLL ABI widths are declarations, not ordinary APL variable types.
include >> "kernel32.dll"

DLLfunc U32 kernel32::GetCurrentProcessId()
DLLfunc Int kernel32::GetTickCount64()
DLLfunc Ptr kernel32::GetCurrentProcess()
DLLfunc Void kernel32::Sleep(U32 milliseconds)

AVInt std::main() {
  kernel32::Sleep(1)
  out kernel32::GetCurrentProcessId()
  out kernel32::GetTickCount64()
  out kernel32::GetCurrentProcess()
  return 0
}
