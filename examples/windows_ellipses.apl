include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_ellipses.apl requires Windows"][1])
  }

  VTime surface = winABS.create_surface("APL backbuffer ellipses", 520, 360)
  if surface == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  AVInt background = winABS.rgb(18, 24, 38)
  List ellipses = [
    [45, 55, 210, 190, winABS.rgb(50, 170, 255), winABS.rgb(220, 240, 255), 3],
    [250, 40, 455, 145, winABS.rgb(255, 150, 70), winABS.rgb(255, 225, 180), 5],
    [225, 170, 370, 315, winABS.rgb(115, 220, 130), winABS.rgb(225, 255, 225), 2]
  ]

  winABS.show(surface)
  if winABS.paint_backbuffer_ellipses(surface, 520, 360, background, ellipses) != true {
    winABS.destroy(surface)
    return(ERR=["ellipse backbuffer paint failed"][1])
  }
  winABS.sleep(5000)
  winABS.destroy(surface)
  return 0
}
