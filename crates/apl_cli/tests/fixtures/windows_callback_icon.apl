include >> winABS

AVInt std::main() {
  AVStr class_name = std::join(["APL.Icon.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["callback failed"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    return(ERR=["register failed"][2])
  }

  out winABS.load_icon_file("@ICON_PATH@", 0, 16) == 0
  VTime icon = winABS.load_icon_file("@ICON_PATH@", 0, 0)
  if icon == 0 {
    return(ERR=["icon failed"][3])
  }
  out memory::where(icon, 0) != NONE

  CallbackWindowConfig config = CallbackWindowConfig()
  config.class_name = class_name
  config.icon = icon
  VTime window = config.create()
  if window == 0 {
    return(ERR=["window failed"][4])
  }
  VTime icon_address = memory::where(icon, 0)
  out user32::SendMessageW(window, windows.WM_GETICON, windows.ICON_BIG, 0) == icon_address
  out user32::SendMessageW(window, windows.WM_GETICON, windows.ICON_SMALL, 0) == icon_address
  out winABS.clear_window_icon(window)
  out user32::SendMessageW(window, windows.WM_GETICON, windows.ICON_BIG, 0) == 0
  out winABS.destroy_icon(icon)

  winABS.destroy(window)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  return 0
}
