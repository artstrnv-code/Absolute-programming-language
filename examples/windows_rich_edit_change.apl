include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_rich_edit_change.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.RichEditChange.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL RichEdit change event", 600, 360)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime editor = winABS.create_rich_edit(window, "Type to update the line counter.\n", 16, 16, 552, 280)
  VTime status = winABS.create_label(window, "Lines: 1", 16, 308, 552, 28)
  if (editor == 0) or (status == 0) {
    if editor != 0 {
      winABS.destroy(editor)
    }
    if status != 0 {
      winABS.destroy(status)
    }
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create RichEdit controls"][1])
  }

  winABS.rich_edit_set_event_mask(editor, windows.ENM_CHANGE)
  VTime editor_address = memory::where(editor, 0)
  winABS.show(window)
  winABS.focus(editor)

  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))
    if message == windows.WM_COMMAND {
      VTime source = std::int(std::get(event, 3))
      if source == editor_address {
        VTime lines = winABS.edit_line_count(editor)
        winABS.set_text(status, std::join(["Lines: ", std::str(lines)], ""))
      }
    }
    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  windows::retire(editor)
  windows::retire(status)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
