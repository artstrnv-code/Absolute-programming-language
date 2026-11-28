include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_menu_state.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.MenuState.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL menu state", 480, 260)
  VTime menu = winABS.create_menu()
  if (window == 0) or (menu == 0) {
    if window != 0 {
      winABS.destroy(window)
    }
    if menu != 0 {
      winABS.destroy_menu(menu)
    }
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create window or menu"][1])
  }

  if winABS.append_menu_item(menu, 1001, "Marker") != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["AppendMenuW failed"][1])
  }
  if winABS.append_menu_item(menu, 1002, "Enable or disable marker") != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["AppendMenuW failed"][1])
  }
  if winABS.append_menu_item(menu, 1003, "Exit") != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["AppendMenuW failed"][1])
  }
  if winABS.attach_menu(window, menu) != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["SetMenu failed"][1])
  }
  if winABS.set_menu_item_enabled(window, menu, 1001, false) != true {
    winABS.detach_menu(window)
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["EnableMenuItem failed"][1])
  }

  AVBool marker_enabled = false
  AVBool marker_checked = false
  winABS.show(window)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    AVInt message = std::int(std::get(event, 1))
    if message == windows.WM_COMMAND {
      AVInt command = std::int(std::get(event, 2))
      if command == 1001 {
        AVBool next_checked = marker_checked != true
        if winABS.set_menu_item_checked(window, menu, 1001, next_checked) == true {
          marker_checked = next_checked
        }
      } else if command == 1002 {
        AVBool next_enabled = marker_enabled != true
        if winABS.set_menu_item_enabled(window, menu, 1001, next_enabled) == true {
          marker_enabled = next_enabled
        }
      } else if command == 1003 {
        winABS.destroy(window)
      }
    }
    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_menu_surface(window, menu)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
