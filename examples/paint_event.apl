include >> windows

class PaintDemo {
  class::inheritance "WindowApplication"
  AVInt paint_count = 0

  func anys VTime __init__(anys VTime window) {
    self.window = window
    windows.set_deferred_close(window, true)
  }

  override func on_paint(raw) {
    WindowEvent event = WindowEvent(raw)
    if event.window == self.window {
      self.paint_count += 1
      out "WM_PAINT received\n"
    }
    return true
  }
}

AVInt std::main() {
  if windows::WM_PAINT != 15 {
    return(ERR=["windows::WM_PAINT contract mismatch"][1])
  }

  WindowConfig config = WindowConfig()
  config.title = "APL WM_PAINT demo"
  config.width = 960
  config.height = 640

  VTime window = config.create()
  PaintDemo demo = PaintDemo(window)
  WindowApplication application = demo
  windows::show_window(window)
  windows::invalidate_window(window, false)
  return std::int(application.run())
}
