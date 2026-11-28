include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_rich_edit_position.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Position.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL editor position", 700, 340)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime editor = winABS.create_rich_edit(window, "Move the caret or select text.\nAPL reports one-based line and column.\nPositions count UTF-16 code units.", 16, 16, 652, 190)
  VTime status = winABS.create_label(window, "Line 1, column 1", 16, 220, 652, 28)
  if ((editor == 0) or (status == 0)) or (winABS.rich_edit_set_event_mask(editor, windows.ENM_SELCHANGE) == NONE) {
    if editor != 0 {
      windows::retire(editor)
    }
    if status != 0 {
      windows::retire(status)
    }
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create or configure RichEdit controls"][1])
  }

  winABS.show(window)
  winABS.focus(editor)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    AVInt message = std::int(std::get(event, 1))
    if message == windows.WM_NOTIFY {
      VTime selection = winABS.rich_edit_selection_change(event)
      if selection != NONE {
        VTime position = winABS.edit_position_from_char(editor, std::int(std::get(selection, 3)))
        if position != NONE {
          AVStr label = std::join([
            "Line ",
            std::str(std::int(std::get(position, 0)) + 1),
            ", column ",
            std::str(std::int(std::get(position, 1)) + 1),
            "  (selection ",
            std::str(std::get(selection, 2)),
            " .. ",
            std::str(std::get(selection, 3)),
            ")"
          ], "")
          winABS.set_text(status, label)
        }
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
