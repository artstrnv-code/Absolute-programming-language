include >> winABS

AVInt std::main() {
  VTime surface = winABS::create_surface("APL rectangles", 480, 320)
  if surface == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  List rectangles = [
    [40, 45, 150, 80, winABS::rgb(50, 170, 255)],
    [235, 90, 180, 120, winABS::rgb(255, 150, 70)],
    [110, 180, 100, 75, winABS::rgb(115, 220, 130)]
  ]
  winABS::show(surface)
  AVBool painted = winABS::paint_backbuffer_rectangles(surface, 480, 320, winABS::rgb(18, 24, 38), rectangles)
  if painted != true {
    winABS::destroy(surface)
    return(ERR=["rectangle backbuffer paint failed"][1])
  }
  winABS::sleep(5000)
  winABS::destroy(surface)
  return 0
}
