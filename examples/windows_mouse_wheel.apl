include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_mouse_wheel.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.MouseWheel.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL mouse wheel", 480, 220)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }
  VTime label = winABS.create_label(window, "Scroll vertically or horizontally", 20, 24, 430, 32)
  if label == 0 {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create wheel status label"][1])
  }

  winABS.show(window)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    AVInt message = std::int(std::get(event, 1))
    if (message == windows.WM_MOUSEWHEEL) or (message == windows.WM_MOUSEHWHEEL) {
      AVInt delta = winABS.mouse_wheel_delta(event)
      VTime position = winABS.mouse_wheel_position(window, event)
      AVStr axis = "vertical"
      if message == windows.WM_MOUSEHWHEEL {
        axis = "horizontal"
      }
      if position != NONE {
        AVInt x = std::int(std::get(position, 0))
        AVInt y = std::int(std::get(position, 1))
        winABS.set_text(label, std::join([axis, " delta: ", std::str(delta), "  client x=", std::str(x), " y=", std::str(y)], ""))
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
