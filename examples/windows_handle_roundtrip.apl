include >> windows

AVInt std::main() {
  VTime device = user32::GetDC(0)
  if device == 0 {
    return(ERR=["GetDC failed"][1])
  }

  AVInt released = user32::ReleaseDC(0, device)
  if released == 0 {
    return(ERR=["ReleaseDC failed"][2])
  }

  out windows::retire(device)
  return 0
}
