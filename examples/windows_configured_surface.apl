include >> winABS

AVInt std::main() {
  AVStr class_name = std::join(["APL.Configured.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["callback failed"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["register failed"][2])
  }

  out winABS.create_callback_surface_configured(class_name, "invalid", 10, 20, 0, 100, windows.WS_POPUP, 0) == 0
  out winABS.create_callback_surface_configured(class_name, "invalid", 10, 20, 200, 100, -1, 0) == 0
  CallbackWindowConfig config = CallbackWindowConfig()
  config.class_name = class_name
  config.title = "APL configured surface"
  config.x = 100
  config.y = 120
  config.width = 240
  config.height = 160
  config.style = windows.WS_POPUP
  config.extended_style = windows.WS_EX_TOOLWINDOW
  VTime window = config.create()
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][3])
  }
  VTime bounds = winABS.window_bounds(window)
  out (std::get(bounds, 0) == 100) and (std::get(bounds, 1) == 120)
  out (std::get(bounds, 2) == 240) and (std::get(bounds, 3) == 160)
  out user32::GetWindowLongPtrW(window, windows.GWL_EXSTYLE) == windows.WS_EX_TOOLWINDOW

  winABS.destroy(window)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  return 0
}
