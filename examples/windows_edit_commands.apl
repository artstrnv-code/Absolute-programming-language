include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_edit_commands.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.EditCommands.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL edit commands", 560, 300)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime edit = winABS.create_rich_edit(window, "Select text, then use the buttons below.", 16, 16, 512, 200)
  VTime select_button = winABS.create_button(window, "Select all", 16, 230, 92, 30)
  VTime insert_button = winABS.create_button(window, "Insert APL", 116, 230, 92, 30)
  VTime copy_button = winABS.create_button(window, "Copy", 216, 230, 92, 30)
  VTime paste_button = winABS.create_button(window, "Paste", 316, 230, 92, 30)
  VTime undo_button = winABS.create_button(window, "Undo", 416, 230, 92, 30)

  if (((edit == 0) or (select_button == 0)) or ((insert_button == 0) or (copy_button == 0))) or ((paste_button == 0) or (undo_button == 0)) {
    if edit != 0 {
      winABS.destroy(edit)
    }
    if select_button != 0 {
      winABS.destroy(select_button)
    }
    if insert_button != 0 {
      winABS.destroy(insert_button)
    }
    if copy_button != 0 {
      winABS.destroy(copy_button)
    }
    if paste_button != 0 {
      winABS.destroy(paste_button)
    }
    if undo_button != 0 {
      winABS.destroy(undo_button)
    }
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create edit controls"][1])
  }

  VTime select_address = memory::where(select_button, 0)
  VTime insert_address = memory::where(insert_button, 0)
  VTime copy_address = memory::where(copy_button, 0)
  VTime paste_address = memory::where(paste_button, 0)
  VTime undo_address = memory::where(undo_button, 0)

  winABS.show(window)
  winABS.focus(edit)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))

    if message == windows.WM_COMMAND {
      VTime source = std::int(std::get(event, 3))
      if source == select_address {
        winABS.edit_select_all(edit)
      } else if source == insert_address {
        winABS.edit_replace_selection(edit, "APL", true)
      } else if source == copy_address {
        winABS.edit_copy(edit)
      } else if source == paste_address {
        winABS.edit_paste(edit)
      } else if source == undo_address {
        winABS.edit_undo(edit)
      }
    }

    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  windows::retire(edit)
  windows::retire(select_button)
  windows::retire(insert_button)
  windows::retire(copy_button)
  windows::retire(paste_button)
  windows::retire(undo_button)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)

  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
