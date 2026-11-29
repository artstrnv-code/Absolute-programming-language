include >> winABS

AVInt std::main() {
  AVStr class_name = std::join(["APL.ControlConfig.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if winABS.register_window_class(class_name, callback) != true {
    return(ERR=["register failed"][1])
  }
  VTime window = winABS.create_callback_surface(class_name, "ControlConfig test", 300, 180)
  if window == 0 {
    return(ERR=["window failed"][2])
  }
  ControlConfig config = ControlConfig()
  config.class_name = "BUTTON"
  config.text = "APL button"
  config.id = 1001
  config.x = 20
  config.y = 24
  config.width = 150
  config.height = 32
  config.style = windows.WS_CHILD + windows.WS_VISIBLE
  config.extended_style = windows.WS_EX_CLIENTEDGE
  VTime control = config.create(window)
  if control == 0 {
    return(ERR=["control failed"][3])
  }
  out user32::GetWindowLongPtrW(control, windows.GWLP_ID) == 1001
  out user32::GetWindowLongPtrW(control, windows.GWL_EXSTYLE) == windows.WS_EX_CLIENTEDGE
  out winABS.get_text(control) == "APL button"
  config.id = 65536
  out config.create(window) == 0
  winABS.destroy(control)
  winABS.destroy(window)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  return 0
}
