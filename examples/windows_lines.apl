include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_lines.apl requires Windows"][1])
  }

  VTime surface = winABS.create_surface("APL backbuffer lines", 520, 360)
  if surface == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  AVInt background = winABS.rgb(18, 24, 38)
  AVInt axis = winABS.rgb(110, 125, 150)
  List lines = [
    [42, 300, 478, 300, axis, 2],
    [42, 300, 42, 38, axis, 2],
    [42, 265, 120, 230, winABS.rgb(50, 170, 255), 3],
    [120, 230, 198, 244, winABS.rgb(50, 170, 255), 3],
    [198, 244, 286, 150, winABS.rgb(50, 170, 255), 3],
    [286, 150, 378, 175, winABS.rgb(50, 170, 255), 3],
    [378, 175, 478, 62, winABS.rgb(50, 170, 255), 3],
    [42, 300, 478, 62, winABS.rgb(255, 150, 70), 1]
  ]

  winABS.show(surface)
  if winABS.paint_backbuffer_lines(surface, 520, 360, background, lines) != true {
    winABS.destroy(surface)
    return(ERR=["line backbuffer paint failed"][1])
  }
  winABS.sleep(5000)
  winABS.destroy(surface)
  return 0
}
