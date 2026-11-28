include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_accelerators.apl requires Windows"][1])
  }

  AVInt run_command = 5101
  AVInt save_command = 5102
  List entries = [
    [windows.VK_F5, run_command, 0],
    [windows.VK_S, save_command, windows.FCONTROL]
  ]
  VTime accelerators = winABS.create_accelerator_table(entries)
  if accelerators == 0 {
    return(ERR=["CreateAcceleratorTableW failed"][1])
  }

  AVStr class_name = std::join(["APL.Accelerators.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL keyboard shortcuts", 560, 220)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["CreateWindowExW failed"][1])
  }
  VTime status = winABS.create_label(window, "Press F5 or Ctrl+S", 24, 32, 500, 32)
  if status == 0 {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not create status control"][1])
  }
  VTime editor = winABS.create_edit(window, "Type here; shortcuts still work", 24, 80, 500, 32)
  if editor == 0 {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not create edit control"][1])
  }

  winABS.show(window)
  if winABS.focus(editor) != true {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not focus edit control"][1])
  }
  VTime step = winABS.wait_callback_accelerated(callback, window, accelerators)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    AVInt message = std::int(std::get(event, 1))
    if message == windows.WM_COMMAND {
      VTime command = std::int(std::get(event, 2))
      if command == run_command {
        winABS.set_text(status, "F5: Run command received")
      }
      if command == save_command {
        winABS.set_text(status, "Ctrl+S: Save command received")
      }
    }
    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback_accelerated(callback, window, accelerators)
  }

  winABS.release_callback_surface(window)
  windows::retire(status)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  winABS.destroy_accelerator_table(accelerators)
  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
