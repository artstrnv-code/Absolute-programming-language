include >> winABS

AVInt std::main() {
  out winABS::rgb(50, 170, 255)
  VTime surface = winABS::create_surface("APL smoke", 240, 160)
  out surface != 0
  out winABS::show(surface)
  out winABS::paint_backbuffer_color(surface, 2147483648, 1, 0) == false
  out winABS::paint_backbuffer_color(surface, 240, 160, winABS::rgb(18, 24, 38))
  out winABS::paint_backbuffer_rectangles(surface, 240, 160, 0, [1]) == false
  out winABS::paint_backbuffer_cross(surface, 240, 160, winABS::rgb(18, 24, 38), winABS::rgb(50, 170, 255))
  winABS::destroy(surface)
  return 0
}
