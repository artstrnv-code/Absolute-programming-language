include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_rich_edit_format.apl requires Windows"][1])
  }

  AVStr source = "func hello() {\n  out \"hi\"\n}\n"
  VTime window = winABS.create_surface("APL RichEdit formatting", 640, 420)
  if window == 0 {
    return(ERR=["CreateWindowExW failed"][1])
  }
  VTime editor = winABS.create_rich_edit(window, source, 16, 16, 592, 340)
  if editor == 0 {
    winABS.destroy(window)
    return(ERR=["could not create RichEdit control"][1])
  }

  AVBool mono_font = winABS.rich_edit_set_font(editor, 0, -1, "Consolas", 12)
  AVBool keyword_colored = winABS.rich_edit_set_text_color(editor, 0, 4, winABS.rgb(70, 150, 255))
  AVBool function_backed = winABS.rich_edit_set_background_color(editor, 5, 10, winABS.rgb(45, 55, 70))
  AVBool function_bold = winABS.rich_edit_set_bold(editor, 5, 10, true)
  AVBool keyword_underlined = winABS.rich_edit_set_underline(editor, 18, 21, true)
  AVBool string_colored = winABS.rich_edit_set_text_color(editor, 21, 25, winABS.rgb(230, 170, 80))
  AVBool string_italic = winABS.rich_edit_set_italic(editor, 21, 25, true)
  if ((((((mono_font != true) or (keyword_colored != true)) or (function_backed != true)) or (function_bold != true)) or (keyword_underlined != true)) or (string_colored != true)) or (string_italic != true) {
    winABS.destroy(editor)
    winABS.destroy(window)
    return(ERR=["RichEdit rejected a character format"][1])
  }

  winABS.show(window)
  winABS.focus(editor)
  winABS.wait_until_closed(window)
  windows::retire(editor)
  return 0
}
