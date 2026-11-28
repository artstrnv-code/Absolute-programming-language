include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_rich_edit_replace_all.apl requires Windows"][1])
  }

  VTime window = winABS.create_surface("APL RichEdit replace all", 700, 320)
  if window == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime status = winABS.create_label(window, "Replace every whole-word 'old' with 'new'.", 12, 12, 660, 24)
  VTime editor = winABS.create_rich_edit(window, "old value\nolder word\nold again", 12, 44, 660, 220)
  if (status == 0) or (editor == 0) {
    winABS.destroy(window)
    return(ERR=["could not create RichEdit controls"][1])
  }

  VTime result = winABS.rich_edit_replace_all(editor, "old", "new", false, true)
  if result == NONE {
    winABS.destroy(editor)
    winABS.destroy(window)
    return(ERR=["replace-all did not return a result"][1])
  }

  AVBool complete = std::get(result, 0)
  AVInt replaced = std::int(std::get(result, 1))
  if complete == true {
    winABS.set_text(status, std::join(["Replaced ", std::str(replaced), " whole-word matches."], ""))
  } else {
    winABS.set_text(status, std::join(["Stopped after ", std::str(replaced), " replacements."], ""))
  }

  winABS.show(window)
  winABS.focus(editor)
  winABS.wait_until_closed(window)
  windows::retire(editor)
  return 0
}
