include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_menu.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Menu.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "menu", 480, 260)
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

  if winABS.append_menu_item(menu, 1001, "Show message") != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["AppendMenuW failed"][1])
  }
  if winABS.append_menu_separator(menu) != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["AppendMenuW separator failed"][1])
  }
  if winABS.append_menu_item(menu, 1004, "Add a menu item") != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["AppendMenuW failed"][1])
  }
  if winABS.append_menu_item(menu, 1002, "Exit") != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["AppendMenuW failed"][1])
  }
  if winABS.attach_menu(window, menu) != true {
    winABS.detach_menu(window)
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["SetMenu failed"][1])
  }

  AVInt next_command = 1005
  winABS.show(window)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))
    if message == windows.WM_COMMAND {
      VTime command = std::int(std::get(event, 2))
      if command == 1001 {
        winABS.message_box("APL", "Menu command reached APL", winABS.MB_OK)
      } else if command == 1002 {
        winABS.destroy(window)
      } else if command == 1004 {
        AVStr label = std::join(["Dynamic item ", std::str(next_command)], "")
        if winABS.add_menu_item(window, menu, next_command, label) != true {
          winABS.message_box("APL", "Could not append the menu item", winABS.MB_ICONERROR)
        } else {
          next_command += 1
        }
      } else if command >= 1005 {
        winABS.message_box("APL", "Dynamic menu command reached APL", winABS.MB_OK)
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
