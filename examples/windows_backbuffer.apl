include >> winABS

AVInt std::main() {
  VTime surface = winABS::create_surface("APL backbuffer", 480, 320)
  if surface == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  winABS::show(surface)
  AVBool painted = winABS::paint_backbuffer_cross(surface, 480, 320, winABS::rgb(18, 24, 38), winABS::rgb(50, 170, 255))
  if painted != true {
    winABS::destroy(surface)
    return(ERR=["backbuffer paint failed"][1])
  }
  winABS::sleep(5000)
  winABS::destroy(surface)
  return 0
}
