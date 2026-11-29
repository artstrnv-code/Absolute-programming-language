include >> winABS

AVInt std::main() {
  AVStr class_name = std::join(["APL.Timer.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  out std::get(winABS.wait_callback_timeout(callback, 0), 0) == 2
  if winABS.register_window_class(class_name, callback) != true {
    return(ERR=["register failed"][1])
  }
  VTime window = winABS.create_callback_surface(class_name, "Timer test", 240, 160)
  if window == 0 {
    return(ERR=["window failed"][2])
  }
  out winABS.set_timer(window, 0, 20) == false
  out winABS.set_timer(window, 7, 20)
  AVBool received = false
  AVInt attempts = 0
  while (received == false) (100) {
    VTime step = winABS.wait_callback_timeout(callback, 100)
    if std::get(step, 0) == 1 {
      received = winABS.is_timer_event(std::get(step, 1), window, 7)
    }
    attempts += 1
  }
  out received
  out winABS.kill_timer(window, 7)
  winABS.destroy(window)
  winABS.unregister_window_class(class_name)
  winABS.post_quit(0)
  AVBool quit_seen = false
  while (quit_seen == false) (100) {
    VTime step = winABS.wait_callback_timeout(callback, 20)
    if std::get(step, 0) == 0 {
      quit_seen = true
    }
  }
  out quit_seen
  windows::destroy_callback(callback)
  return 0
}
