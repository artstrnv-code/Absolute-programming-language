include >> winABS

func AVBool layout_editor(anys VTime window, anys VTime status, anys VTime source, anys VTime input_pane, anys VTime output) {
  VTime size = winABS.client_size(window)
  if size == NONE {
    return false
  }

  AVInt width = std::int(std::get(size, 0))
  AVInt height = std::int(std::get(size, 1))
  if (width < 240) or (height < 180) {
    return false
  }

  AVInt pane_height = std::int((height - 104) / 3)
  AVInt editor_height = pane_height * 2
  AVInt output_height = height - editor_height - pane_height - 72

  AVBool status_ok = winABS.set_bounds(status, 8, 8, width - 16, 22)
  AVBool source_ok = winABS.set_bounds(source, 8, 38, width - 16, editor_height)
  AVBool input_ok = winABS.set_bounds(input_pane, 8, 46 + editor_height, width - 16, pane_height)
  AVBool output_ok = winABS.set_bounds(output, 8, 54 + editor_height + pane_height, width - 16, output_height)
  return (((status_ok and source_ok) and input_ok) and output_ok)
}

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_layout.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Layout.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate default window procedure"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL resizable editor layout", 720, 560)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime status = winABS.create_label(window, "Resize the window; each pane follows the client area.", 8, 8, 680, 22)
  VTime source = winABS.create_rich_edit(window, "AVInt std::main() {\n  out \"hello from APL\"\n  return 0\n}", 8, 38, 680, 300)
  VTime input_pane = winABS.create_multiline_edit(window, "Input", 8, 346, 680, 90)
  VTime output = winABS.create_readonly_multiline_edit(window, "Output", 8, 444, 680, 90)
  if (((status == 0) or (source == 0)) or ((input_pane == 0) or (output == 0))) {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create editor panes"][1])
  }

  if layout_editor(window, status, source, input_pane, output) != true {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not lay out editor panes"][1])
  }
  winABS.show(window)
  winABS.focus(source)

  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1) (-1) {
    VTime event = std::get(step, 1)
    VTime message = std::int(std::get(event, 1))
    if message == windows.WM_SIZE {
      if layout_editor(window, status, source, input_pane, output) != true {
        winABS.set_text(status, "Window is too small for the full layout.")
      }
    }
    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    step = winABS.wait_callback(callback)
  }

  winABS.release_callback_surface(window)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
