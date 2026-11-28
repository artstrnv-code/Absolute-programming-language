include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_rich_edit_find.apl requires Windows"][1])
  }

  AVStr source = "Search this RichEdit text. Search can match a whole word or a fragment.\n"
  VTime window = winABS.create_surface("APL RichEdit search", 640, 260)
  if window == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }
  VTime editor = winABS.create_rich_edit(window, source, 16, 16, 592, 190)
  if editor == 0 {
    winABS.destroy(window)
    return(ERR=["could not create RichEdit control"][1])
  }

  VTime found_range = winABS.rich_edit_find_text(editor, "whole word", 0, -1, false, true)
  if found_range == NONE {
    winABS.destroy(editor)
    winABS.destroy(window)
    return(ERR=["search text was not found"][1])
  }
  winABS.edit_set_selection(editor, std::int(std::get(found_range, 0)), std::int(std::get(found_range, 1)))

  winABS.show(window)
  winABS.focus(editor)
  winABS.wait_until_closed(window)
  windows::retire(editor)
  return 0
}
