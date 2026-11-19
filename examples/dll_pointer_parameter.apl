# A Ptr parameter accepts a registered raw-memory descriptor, not just a
# numeric address. lstrlenW receives a UTF-16 raw buffer.
include >> raw_memory
include >> "kernel32.dll"

DLLfunc I32 kernel32::lstrlenW(Ptr value)

AVInt std::main() {
  AVBytes module_name = std::windows_utf16("kernel32.dll")
  out std::len(module_name)
  VTime wide_name = memory::malloc(std::len(module_name))
  memory::write(wide_name, 0, module_name)
  out kernel32::lstrlenW(wide_name)
  memory::mark(wide_name)
  memory::free()
  return 0
}
