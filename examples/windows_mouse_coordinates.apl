include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_mouse_coordinates.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Mouse.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL mouse coordinates", 480, 220)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime label = winABS.create_label(window, "Click a mouse button in the window", 20, 24, 420, 32)
  if label == 0 {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create coordinate label"][1])
  }

  winABS.show(window)
  AVBool dragging = false
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    AVInt message = std::int(std::get(event, 1))
    AVStr button = ""
    AVBool pressed = false
    VTime button_event = winABS.mouse_button(event)
    if button_event != NONE {
      button = std::str(std::get(button_event, 0))
      pressed = std::get(button_event, 1)
      if pressed == true {
        dragging = winABS.capture_mouse(window)
      } else {
        winABS.release_mouse_capture(window)
        dragging = false
      }
    }
    if message == windows.WM_CAPTURECHANGED {
      dragging = false
    }
    if (pressed == true) or ((message == windows.WM_MOUSEMOVE) and (dragging == true)) {
      VTime position = winABS.mouse_position(event)
      if position != NONE {
        AVInt x = std::int(std::get(position, 0))
        AVInt y = std::int(std::get(position, 1))
        AVStr action = button
        if action == "" {
          action = "drag"
        }
        AVStr text = std::join([action, "  x=", std::str(x), "  y=", std::str(y)], "")
        winABS.set_text(label, text)
      }
    }
    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  windows::retire(label)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
