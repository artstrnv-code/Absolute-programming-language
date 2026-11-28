include >> winABS

AVInt std::main() {
  AVStr class_name = std::join(["APL.TimedAccelerator.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if winABS.register_window_class(class_name, callback) != true {
    return(ERR=["register failed"][1])
  }
  VTime window = winABS.create_callback_surface(class_name, "Timed accelerator test", 240, 160)
  VTime accelerators = winABS.create_accelerator_table([[windows.VK_F5, 7001, 0]])
  if (window == 0) or (accelerators == 0) {
    return(ERR=["create failed"][2])
  }
  # Drain creation notifications; a zero timeout must eventually report idle.
  AVBool idle = false
  while (idle == false) (100) {
    VTime step = winABS.wait_callback_accelerated_timeout(callback, window, accelerators, 0)
    idle = std::get(step, 0) == 2
  }
  out idle
  VTime invalid = winABS.wait_callback_accelerated_timeout(callback, window, accelerators, -1)
  out std::get(invalid, 0) == -1
  out user32::PostMessageW(window, windows.WM_KEYDOWN, windows.VK_F5, 1)
  AVBool received = false
  while (received == false) (20) {
    VTime step = winABS.wait_callback_accelerated_timeout(callback, window, accelerators, 50)
    if std::get(step, 0) == 1 {
      received = winABS.is_accelerator_command(std::get(step, 1), 7001)
    }
  }
  out received
  winABS.post_quit(0)
  AVBool quit = false
  while (quit == false) (100) {
    VTime step = winABS.wait_callback_accelerated_timeout(callback, window, accelerators, 0)
    quit = std::get(step, 0) == 0
  }
  out quit
  winABS.destroy(window)
  winABS.destroy_accelerator_table(accelerators)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  return 0
}
