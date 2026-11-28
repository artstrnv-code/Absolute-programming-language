include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_controls.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Controls.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL controls", 560, 420)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime editor = winABS.create_multiline_edit(window, "Type text here", 16, 16, 510, 180)
  VTime copy_button = winABS.create_button(window, "Copy to output", 16, 208, 140, 32)
  VTime output = winABS.create_readonly_multiline_edit(window, "Output appears here", 16, 254, 510, 120)
  if (((editor == 0) or (copy_button == 0)) or (output == 0)) {
    if editor != 0 {
      winABS.destroy(editor)
    }
    if copy_button != 0 {
      winABS.destroy(copy_button)
    }
    if output != 0 {
      winABS.destroy(output)
    }
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create child controls"][1])
  }

  VTime button_address = memory::where(copy_button, 0)
  winABS.show(window)
  winABS.focus(editor)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))
    if message == windows.WM_COMMAND {
      VTime source = std::int(std::get(event, 3))
      if source == button_address {
        winABS.set_text(output, winABS.get_text(editor))
      }
    }
    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  windows::retire(editor)
  windows::retire(copy_button)
  windows::retire(output)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
