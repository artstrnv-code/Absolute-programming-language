include >> winABS

AVInt std::main() {
  if winABS::available() != true {
    return(ERR=["windows_config.apl requires Windows"][1])
  }

  WindowConfig window_config = WindowConfig()
  window_config.title = "APL window from editable config"
  window_config.width = 560
  window_config.height = 320
  window_config.x = 120
  window_config.y = 90
  window_config.style = windows.WS_OVERLAPPEDWINDOW
  window_config.extended_style = windows.WS_EX_APPWINDOW
  window_config.minimum_width = 420
  window_config.minimum_height = 240

  VTime window = window_config.create()
  if window <= 0 {
    return(ERR=["could not create the configured window"][1])
  }

  ControlConfig label_config = ControlConfig()
  label_config.text = "Change fields in the config classes before creating the window."
  label_config.id = 1001
  label_config.x = 16
  label_config.y = 16
  label_config.width = 500
  label_config.height = 28
  VTime label = label_config.create(window)
  if label <= 0 {
    std::windows_destroy_window(window)
    return(ERR=["could not create the configured label"][1])
  }

  std::windows_show_window(window)
  return std::windows_run_message_loop()
}
