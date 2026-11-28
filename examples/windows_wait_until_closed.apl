include >> winABS

AVInt std::main() {
  VTime surface = winABS::create_surface("APL message loop", 480, 320)
  if surface == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  winABS::show(surface)
  if winABS::paint_backbuffer_cross(
    surface, 480, 320,
    winABS::rgb(18, 24, 38),
    winABS::rgb(50, 170, 255)) != true {
    winABS::destroy(surface)
    return(ERR=["backbuffer paint failed"][1])
  }

  # Close the window with its normal title-bar button.
  AVInt exit_status = winABS::wait_until_closed(surface)
  return exit_status
}
