include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_redraw.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Redraw.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL invalidation and repaint", 640, 400)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  AVInt background = winABS.rgb(18, 24, 38)
  AVInt blue = winABS.rgb(50, 170, 255)
  AVInt orange = winABS.rgb(255, 150, 70)
  AVInt color = blue
  winABS.show(window)

  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))

    if message == windows.WM_PAINT {
      VTime size = winABS.client_size(window)
      if size != NONE {
        winABS.paint_backbuffer_cross(
          window, std::int(std::get(size, 0)), std::int(std::get(size, 1)),
          background, color)
      }
    }

    if message == windows.WM_LBUTTONDOWN {
      if color == blue {
        color = orange
      } else {
        color = blue
      }
      winABS.invalidate(window, false)
    }

    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }

    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)

  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
