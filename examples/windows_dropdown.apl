include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_dropdown.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Dropdown.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL dropdown", 460, 170)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime choices = winABS.create_dropdown(window, 18, 20, 260, 180)
  VTime selected_label = winABS.create_label(window, "Choose a language", 18, 62, 410, 28)
  if (choices == 0) or (selected_label == 0) {
    winABS.release_callback_surface(window)
    if choices != 0 {
      windows::retire(choices)
    }
    if selected_label != 0 {
      windows::retire(selected_label)
    }
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create dropdown controls"][1])
  }

  if winABS.dropdown_add_item(choices, "APL") < 0 {
    winABS.release_callback_surface(window)
    windows::retire(choices)
    windows::retire(selected_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not add first dropdown item"][1])
  }
  if winABS.dropdown_add_item(choices, "Rust") < 0 {
    winABS.release_callback_surface(window)
    windows::retire(choices)
    windows::retire(selected_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not add second dropdown item"][1])
  }
  if winABS.dropdown_add_item(choices, "C++") < 0 {
    winABS.release_callback_surface(window)
    windows::retire(choices)
    windows::retire(selected_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not add third dropdown item"][1])
  }

  winABS.dropdown_select(choices, 0)
  winABS.set_text(selected_label, "Selected: APL")

  winABS.show(window)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))
    if winABS.command_matches(event, choices, winABS.CBN_SELCHANGE) {
      AVInt index = winABS.dropdown_selection(choices)
      winABS.set_text(selected_label, std::join(["Selected #", std::str(index), ": ", winABS.get_text(choices)], ""))
    }
    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  windows::retire(choices)
  windows::retire(selected_label)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
