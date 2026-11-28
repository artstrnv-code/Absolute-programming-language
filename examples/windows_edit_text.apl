include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_edit_text.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.EditText.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "Read text from APL", 480, 180)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime edit = winABS.create_rich_edit(window, "Type something here", 20, 20, 420, 90)
  VTime button = winABS.create_button(window, "Read text", 20, 64, 120, 30)
  if (edit == 0) or (button == 0) {
    if edit != 0 {
      winABS.destroy(edit)
    }
    if button != 0 {
      winABS.destroy(button)
    }
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create child controls"][1])
  }

  VTime button_address = memory::where(button, 0)
  winABS.show(window)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))

    if message == windows.WM_COMMAND {
      VTime source = std::int(std::get(event, 3))
      if source == button_address {
        VTime text = winABS.rich_edit_get_text(edit)
        if text == NONE {
          winABS.message_box("Could not read the edit text", "APL", winABS.MB_OK)
        } else {
          winABS.message_box(text, "Edit text", winABS.MB_OK)
        }
      }
    }

    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  windows::retire(edit)
  windows::retire(button)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)

  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
