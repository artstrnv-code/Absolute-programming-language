include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_rich_edit_ranges.apl requires Windows"][1])
  }

  AVStr source = "Read this document in bounded ranges.\nEach call reads at most the requested UTF-16 span."
  VTime window = winABS.create_surface("APL RichEdit ranges", 700, 300)
  if window == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }
  VTime editor = winABS.create_rich_edit(window, source, 16, 16, 652, 210)
  if editor == 0 {
    winABS.destroy(window)
    return(ERR=["could not create RichEdit control"][1])
  }

  AVStr first = winABS.rich_edit_get_range_text(editor, 0, 35)
  AVStr second = winABS.rich_edit_get_range_text(editor, 35, 80)
  out first
  out second

  winABS.show(window)
  winABS.focus(editor)
  winABS.wait_until_closed(window)
  windows::retire(editor)
  return 0
}
