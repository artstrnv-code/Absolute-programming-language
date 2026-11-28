include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_polygons.apl requires Windows"][1])
  }

  VTime surface = winABS.create_surface("APL backbuffer polygons", 560, 380)
  if surface == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  AVInt background = winABS.rgb(18, 24, 38)
  List polygons = [
    [winABS.rgb(50, 170, 255), winABS.rgb(220, 240, 255), 3, [[55, 70], [220, 55], [185, 210], [120, 155], [60, 220]]],
    [winABS.rgb(255, 150, 70), winABS.rgb(255, 225, 180), 5, [[300, 65], [485, 65], [445, 155], [485, 245], [300, 245], [340, 155]]],
    [winABS.rgb(115, 220, 130), winABS.rgb(225, 255, 225), 2, [[250, 245], [280, 285], [250, 325], [220, 285]]]
  ]

  winABS.show(surface)
  if winABS.paint_backbuffer_polygons(surface, 560, 380, background, polygons) != true {
    winABS.destroy(surface)
    return(ERR=["polygon backbuffer paint failed"][1])
  }
  winABS.sleep(5000)
  winABS.destroy(surface)
  return 0
}
