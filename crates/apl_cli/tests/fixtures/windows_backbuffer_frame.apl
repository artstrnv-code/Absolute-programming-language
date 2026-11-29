include >> winABS

AVInt std::main() {
  AVStr class_name = std::join(["APL.Frame.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["callback failed"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    return(ERR=["register failed"][2])
  }
  VTime window = winABS.create_callback_surface(class_name, "Frame test", 32, 32)
  if window == 0 {
    return(ERR=["window failed"][3])
  }
  winABS.set_visible(window, true)

  Backbuffer frame = Backbuffer()
  out frame.open(window, 16, 16)
  out frame.open(window, 16, 16) == false
  out frame.clear(255)
  out frame.fill_rect(2, 2, 3, 3, 65280)
  out frame.line(0, 0, 0, 4, 16711680, 1)
  out frame.set_pixel(8, 8, 16711935)
  out frame.get_pixel(2, 2) == 65280
  out frame.get_pixel(0, 0) == 16711680
  out frame.get_pixel(8, 8) == 16711935
  out frame.get_pixel(15, 15) == 255
  out frame.get_pixel(16, 16) == NONE
  out frame.present()
  out frame.close()
  out frame.present() == false
  out frame.open(window, 8, 8)
  out frame.close()

  winABS.destroy(window)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  return 0
}
