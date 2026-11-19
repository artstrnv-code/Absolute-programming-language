include >> "user32.dll"

# ShowWindow takes an integer command in the real API. Declaring it as Bool
# here is a safe ABI probe: a null HWND simply returns false, while the call
# proves that APL true crosses the DLL boundary as integer 1.
DLLfunc Bool user32::ShowWindow(Ptr window, Bool command)

AVInt std::main() {
  out user32::ShowWindow(0, true)
  return 0
}
