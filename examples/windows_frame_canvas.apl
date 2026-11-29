include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_frame_canvas.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.FrameCanvas.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }
  VTime window = winABS.create_callback_surface(class_name, "APL frame canvas", 640, 400)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  Backbuffer frame = Backbuffer()
  winABS.show(window)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))

    if message == windows.WM_PAINT {
      VTime size = winABS.client_size(window)
      if size != NONE {
        AVInt width = std::int(std::get(size, 0))
        AVInt height = std::int(std::get(size, 1))
        if frame.open(window, width, height) {
          frame.clear(winABS.rgb(18, 24, 38))
          frame.fill_rect(width / 4, height / 4, width / 2, height / 2, winABS.rgb(40, 95, 160))
          frame.line(0, 0, width - 1, height - 1, winABS.rgb(255, 200, 80), 2)
          frame.line(width - 1, 0, 0, height - 1, winABS.rgb(255, 200, 80), 2)
          frame.present()
          frame.close()
        }
      }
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
