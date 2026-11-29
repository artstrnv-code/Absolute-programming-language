include >> winABS

AVInt std::main() {
  out winABS.utf16_bytes("") == std::windows_utf16("")
  out winABS.utf16_bytes("ASCII") == std::windows_utf16("ASCII")
  out winABS.utf16_bytes("Привет 😀") == std::windows_utf16("Привет 😀")
  out winABS.utf16_bytes("A\0B") == std::windows_utf16("A\0B")
  VTime pointer = winABS.wide_ptr("Привет 😀")
  out pointer != NONE
  if pointer != NONE {
    out memory::read(pointer, 0, std::len(std::windows_utf16("Привет 😀"))) == std::windows_utf16("Привет 😀")
    memory::mark(pointer)
    memory::free()
  }
  return 0
}
