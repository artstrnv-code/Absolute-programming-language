include >> winABS

AVInt std::main() {
  if winABS::available() != true {
    return(ERR=["windows_process_timeout.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.ProcessTimeout.", std::str(winABS::current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate the default window procedure"][1])
  }
  if winABS::register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS::create_callback_surface(class_name, "APL process polling", 560, 240)
  if window == 0 {
    winABS::unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create the window"][1])
  }
  if winABS::show(window) != true {
    winABS::destroy(window)
    winABS::unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not show the window"][1])
  }

  AVStr command = "echo process started & timeout /t 2 /nobreak >NUL & echo process finished"
  VTime process = windows::start_process("cmd.exe", ["/D", "/Q", "/C", command], "", "")
  if process <= 0 {
    winABS::destroy(window)
    winABS::unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not start the child process"][1])
  }

  AVBool child_running = true
  AVBool window_open = true
  AVBool stop_waiting = false
  AVBool wait_failed = false
  AVInt wait_error = 0
  while (((child_running == true) and (window_open == true)) and (stop_waiting == false)) (-1) {
    VTime step = winABS::wait_callback_timeout(callback, 50)
    AVInt step_status = std::int(std::get(step, 0))
    if step_status == 1 {
      VTime event = std::get(step, 1)
      AVInt message = std::int(std::get(event, 1))
      if ((message == windows.WM_CLOSE) or (message == windows.WM_DESTROY)) {
        window_open = false
      }
    } else if step_status == 0 {
      stop_waiting = true
    } else if step_status == -1 {
      stop_waiting = true
      wait_failed = true
      wait_error = std::int(std::get(step, 1))
    }

    VTime snapshot = windows::poll_process(process)
    if std::get(snapshot, 0) != true {
      child_running = false
    }
  }

  VTime result = NONE
  if child_running == true {
    result = windows::terminate_process(process)
  } else {
    result = windows::wait_process(process)
  }
  if window_open == true {
    winABS::destroy(window)
  } else {
    windows::retire(window)
  }
  winABS::unregister_window_class(class_name)
  windows::destroy_callback(callback)

  if wait_failed == true {
    return(ERR=["waiting for Windows messages failed"][wait_error])
  }

  out std::get(result, 1)
  out std::get(result, 2)
  return std::int(std::get(result, 0))
}
