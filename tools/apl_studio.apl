include >> winABS
include >> fs

func AVStr studio.title(anys VTime path, AVBool dirty) {
  AVStr name = "Untitled"
  if path != "" {
    name = path
  }
  if dirty == true {
    name = std::join([name, "*"], "")
  }
  return std::join(["APL Studio - ", name], "")
}

func AVBool studio.layout(anys VTime window, anys VTime controls) {
  VTime size = winABS.client_size(window)
  if size == NONE {
    return false
  }

  AVInt width = std::int(std::get(size, 0))
  AVInt height = std::int(std::get(size, 1))
  if (width < 560) or (height < 420) {
    return false
  }

  AVInt content_width = width - 16
  AVInt editor_height = std::int((height - 240) / 2)
  AVInt toolbar_y = 8
  AVInt label_y = 46
  AVInt editor_y = 68
  AVInt input_label_y = editor_y + editor_height + 8
  AVInt input_y = input_label_y + 22
  AVInt output_label_y = input_y + 70
  AVInt output_y = output_label_y + 22
  AVInt output_height = height - output_y - 34

  AVBool toolbar_ok = true
  AVInt button_index = 0
  while (button_index < 7) (7) {
    AVInt x = 8 + (button_index * 92)
    AVBool placed = winABS.set_bounds(std::get(controls, button_index), x, toolbar_y, 84, 30)
    toolbar_ok = (toolbar_ok and placed)
    button_index += 1
  } limit {
    fail "APL Studio toolbar layout exceeded its finite limit"
  }

  AVBool source_label_ok = winABS.set_bounds(std::get(controls, 7), 8, label_y, content_width, 20)
  AVBool source_ok = winABS.set_bounds(std::get(controls, 8), 8, editor_y, content_width, editor_height)
  AVBool input_label_ok = winABS.set_bounds(std::get(controls, 9), 8, input_label_y, content_width, 20)
  AVBool input_ok = winABS.set_bounds(std::get(controls, 10), 8, input_y, content_width - 190, 62)
  AVBool send_ok = winABS.set_bounds(std::get(controls, 11), width - 174, input_y, 78, 28)
  AVBool eof_ok = winABS.set_bounds(std::get(controls, 12), width - 88, input_y, 78, 28)
  AVBool output_label_ok = winABS.set_bounds(std::get(controls, 13), 8, output_label_y, content_width, 20)
  AVBool output_ok = winABS.set_bounds(std::get(controls, 14), 8, output_y, content_width, output_height)
  AVBool status_ok = winABS.set_bounds(std::get(controls, 15), 8, height - 26, content_width, 20)

  return (((((((((toolbar_ok and source_label_ok) and source_ok) and input_label_ok) and input_ok) and send_ok) and eof_ok) and output_label_ok) and output_ok) and status_ok)
}

func anys VTime studio.save_document(anys VTime window, anys VTime editor, AVStr current_path, AVBool force_dialog) {
  AVStr path = current_path
  if (force_dialog == true) or (path == "") {
    AVStr filter = "APL source\0*.apl\0All files\0*.*\0"
    VTime saved = winABS.save_file_dialog(window, "Save APL source", filter, "", "apl")
    if std::get(saved, 0) != true {
      return [0, path, NONE]
    }
    path = std::get(saved, 1)
  }

  VTime source = winABS.rich_edit_get_text(editor)
  if source == NONE {
    return [-1, path, NONE]
  }
  if fs::write(path, source) != true {
    return [-1, path, source]
  }
  return [1, path, source]
}

func anys VTime studio.open_document(anys VTime window) {
  AVStr filter = "APL source\0*.apl\0All files\0*.*\0"
  VTime selected = winABS.open_file_dialog(window, "Open APL source", filter, "", "apl")
  if std::get(selected, 0) != true {
    return [0, "", NONE]
  }
  AVStr path = std::get(selected, 1)
  VTime source = fs::read(path)
  if source == NONE {
    return [-1, path, NONE]
  }
  return [1, path, source]
}

func AVStr studio.process_output(AVStr standard_output, AVStr standard_error) {
  if standard_error == "" {
    return standard_output
  }
  if standard_output == "" {
    return std::join(["[stderr]\n", standard_error], "")
  }
  return std::join([standard_output, "\n[stderr]\n", standard_error], "")
}

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["APL Studio requires Windows"][1])
  }

  AVInt run_command = 5201
  AVInt open_command = 5202
  AVInt save_command = 5203
  AVInt save_as_command = 5204
  AVInt check_command = 5205
  AVInt build_command = 5206
  List accelerator_entries = [
    [windows.VK_F5, run_command, 0],
    [windows.VK_F6, check_command, 0],
    [windows.VK_F7, build_command, 0],
    [windows.VK_O, open_command, windows.FCONTROL],
    [windows.VK_S, save_command, windows.FCONTROL],
    [windows.VK_S, save_as_command, windows.FCONTROL + windows.FSHIFT]
  ]
  VTime accelerators = winABS.create_accelerator_table(accelerator_entries)
  if accelerators == 0 {
    return(ERR=["CreateAcceleratorTableW failed"][1])
  }

  AVStr class_name = std::join(["APL.Studio.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["cannot allocate the window callback"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL Studio - Untitled", 960, 760)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime open_button = winABS.create_button(window, "Open", 8, 8, 84, 30)
  VTime save_button = winABS.create_button(window, "Save", 100, 8, 84, 30)
  VTime save_as_button = winABS.create_button(window, "Save As", 192, 8, 84, 30)
  VTime run_button = winABS.create_button(window, "Run (F5)", 284, 8, 84, 30)
  VTime stop_button = winABS.create_button(window, "Stop", 376, 8, 84, 30)
  VTime check_button = winABS.create_button(window, "Check (F6)", 468, 8, 84, 30)
  VTime build_button = winABS.create_button(window, "Build (F7)", 560, 8, 84, 30)
  VTime source_label = winABS.create_label(window, "Source", 8, 46, 920, 20)
  VTime source_editor = winABS.create_rich_edit(window, "AVInt std::main() {\n  out \"Hello from APL Studio\"\n  return 0\n}", 8, 68, 920, 250)
  VTime input_label = winABS.create_label(window, "Program input (send the text below as one submission)", 8, 326, 920, 20)
  VTime input_editor = winABS.create_rich_edit(window, "", 8, 348, 730, 62)
  VTime send_button = winABS.create_button(window, "Send", 778, 348, 78, 28)
  VTime eof_button = winABS.create_button(window, "Send EOF", 864, 348, 78, 28)
  VTime output_label = winABS.create_label(window, "Output", 8, 418, 920, 20)
  VTime output_editor = winABS.create_readonly_multiline_edit(window, "", 8, 440, 920, 260)
  VTime status = winABS.create_label(window, "Ready", 8, 726, 920, 20)
  AVBool controls_ok = true
  if open_button == 0 {
    controls_ok = false
  }
  if save_button == 0 {
    controls_ok = false
  }
  if save_as_button == 0 {
    controls_ok = false
  }
  if run_button == 0 {
    controls_ok = false
  }
  if stop_button == 0 {
    controls_ok = false
  }
  if check_button == 0 {
    controls_ok = false
  }
  if build_button == 0 {
    controls_ok = false
  }
  if source_label == 0 {
    controls_ok = false
  }
  if source_editor == 0 {
    controls_ok = false
  }
  if input_label == 0 {
    controls_ok = false
  }
  if input_editor == 0 {
    controls_ok = false
  }
  if send_button == 0 {
    controls_ok = false
  }
  if eof_button == 0 {
    controls_ok = false
  }
  if output_label == 0 {
    controls_ok = false
  }
  if output_editor == 0 {
    controls_ok = false
  }
  if status == 0 {
    controls_ok = false
  }
  if controls_ok != true {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not create the Studio controls"][1])
  }

  VTime controls = [open_button, save_button, save_as_button, run_button, stop_button, check_button, build_button, source_label, source_editor, input_label, input_editor, send_button, eof_button, output_label, output_editor, status]
  if studio.layout(window, controls) != true {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not lay out the Studio controls"][1])
  }
  if winABS.rich_edit_set_event_mask(source_editor, windows.ENM_CHANGE) == NONE {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not subscribe to source edits"][1])
  }

  AVStr source_path = ""
  AVStr saved_source = winABS.rich_edit_get_text(source_editor)
  AVStr last_output = ""
  AVInt child_process = 0
  AVStr child_action = ""
  winABS.show(window)
  winABS.focus(source_editor)
  VTime step = winABS.wait_callback_accelerated(callback, window, accelerators)
  while (std::get(step, 0) == 1) (1000000000) {
    VTime event = std::get(step, 1)
    AVInt message = std::int(std::get(event, 1))

    if message == windows.WM_SIZE {
      if studio.layout(window, controls) != true {
        winABS.set_text(status, "Resize the window to at least 560 by 420.")
      } else {
        winABS.set_text(status, "Ready")
      }
    }

    AVBool open_requested = ((winABS.is_accelerator_command(event, open_command)) or (winABS.command_from(event, open_button)))
    AVBool save_requested = ((winABS.is_accelerator_command(event, save_command)) or (winABS.command_from(event, save_button)))
    AVBool save_as_requested = ((winABS.is_accelerator_command(event, save_as_command)) or (winABS.command_from(event, save_as_button)))
    # TranslateAccelerator normally marks WM_COMMAND with notification 1.
    # Some Win32 paths (notably RichEdit focus) deliver the same command with
    # notification 0, so match the command ID as a final, source-independent
    # fallback. This keeps F5 reliable without treating child-control commands
    # as Run requests.
    AVBool run_command_event = false
    if message == windows.WM_COMMAND {
      if winABS.command_source_address(event) == 0 {
        run_command_event = winABS.command_identifier(event) == run_command
      }
    }
    AVBool run_requested = ((winABS.is_accelerator_command(event, run_command)) or (run_command_event))
    run_requested = ((run_requested) or (winABS.command_from(event, run_button)))
    AVBool check_command_event = false
    AVBool build_command_event = false
    if message == windows.WM_COMMAND {
      if winABS.command_source_address(event) == 0 {
        check_command_event = winABS.command_identifier(event) == check_command
        build_command_event = winABS.command_identifier(event) == build_command
      }
    }
    AVBool check_requested = ((winABS.is_accelerator_command(event, check_command)) or (check_command_event))
    check_requested = ((check_requested) or (winABS.command_from(event, check_button)))
    AVBool build_requested = ((winABS.is_accelerator_command(event, build_command)) or (build_command_event))
    build_requested = ((build_requested) or (winABS.command_from(event, build_button)))

    if message == windows.WM_COMMAND {
      if winABS.command_from(event, source_editor) {
        AVStr title_source = winABS.rich_edit_get_text(source_editor)
        AVBool dirty = title_source != saved_source
        winABS.set_text(window, studio.title(source_path, dirty))
      }

      if open_requested {
        AVBool continue_open = true
        AVStr open_source = winABS.rich_edit_get_text(source_editor)
        if open_source != saved_source {
          AVInt open_answer = winABS.message_box("Save changes before opening another file?", "APL Studio", windows.MB_YESNOCANCEL)
          if open_answer == windows.IDCANCEL {
            continue_open = false
          } else if open_answer == windows.IDYES {
            VTime open_saved = studio.save_document(window, source_editor, source_path, false)
            if std::get(open_saved, 0) == 1 {
              source_path = std::get(open_saved, 1)
              saved_source = std::get(open_saved, 2)
            } else {
              continue_open = false
              winABS.set_text(status, "Save was cancelled or failed; the file was not opened.")
            }
          }
        }
        if continue_open == true {
          VTime opened = studio.open_document(window)
          if std::get(opened, 0) == 1 {
            source_path = std::get(opened, 1)
            saved_source = std::get(opened, 2)
            winABS.set_text(source_editor, saved_source)
            winABS.set_text(window, studio.title(source_path, false))
            winABS.set_text(status, "Opened source file.")
          } else if std::get(opened, 0) == -1 {
            winABS.set_text(status, "Could not read the selected source file.")
          }
        }
      }

      if (save_requested or save_as_requested) {
        VTime save_result = studio.save_document(window, source_editor, source_path, save_as_requested)
        if std::get(save_result, 0) == 1 {
          source_path = std::get(save_result, 1)
          saved_source = std::get(save_result, 2)
          winABS.set_text(window, studio.title(source_path, false))
          winABS.set_text(status, "Saved source file.")
        } else if std::get(save_result, 0) == -1 {
          winABS.set_text(status, "Could not save the source file.")
        }
      }

      AVStr requested_action = ""
      if run_requested {
        requested_action = "run"
      } else if check_requested {
        requested_action = "check"
      } else if build_requested {
        requested_action = "build"
      }

      if requested_action != "" {
        if child_process != 0 {
          winABS.set_text(status, "A program is already running.")
        } else {
          VTime run_saved = studio.save_document(window, source_editor, source_path, false)
          if std::get(run_saved, 0) != 1 {
            if std::get(run_saved, 0) == -1 {
              winABS.set_text(status, "Save the source before running; the save failed.")
            } else {
              winABS.set_text(status, "Run cancelled because the source was not saved.")
            }
          } else {
            source_path = std::get(run_saved, 1)
            saved_source = std::get(run_saved, 2)
            winABS.set_text(window, studio.title(source_path, false))
            winABS.set_text(output_editor, "")
            last_output = ""
            child_action = requested_action
            if requested_action == "run" {
              child_process = windows::start_interactive_process("apl.exe", ["run", source_path], "")
            } else if requested_action == "check" {
              child_process = windows::start_process("apl.exe", ["--check", source_path], "", "")
            } else {
              child_process = windows::start_process("cmd.exe", ["/D", "/C", "abs.cmd", "build", source_path], "", "")
            }
            if child_process <= 0 {
              child_process = 0
              child_action = ""
              winABS.set_text(status, "Could not start the APL command; keep apl.exe/abs.cmd beside Studio or on PATH.")
            } else if winABS.set_timer(window, 1, 100) != true {
              VTime stopped = windows::terminate_process(child_process)
              child_process = 0
              child_action = ""
              winABS.set_text(status, "Could not start the output timer; the child was stopped.")
            } else {
              if requested_action == "run" {
                winABS.set_text(status, "Running...")
              } else if requested_action == "check" {
                winABS.set_text(status, "Checking...")
              } else {
                winABS.set_text(status, "Building...")
              }
            }
          }
        }
      }

      if winABS.command_from(event, stop_button) {
        if child_process != 0 {
          VTime stopped = windows::terminate_process(child_process)
          child_process = 0
          child_action = ""
          winABS.kill_timer(window, 1)
          if stopped == NONE {
            winABS.set_text(status, "Could not stop the child process.")
          } else {
            last_output = studio.process_output(std::get(stopped, 1), std::get(stopped, 2))
            winABS.set_text(output_editor, last_output)
            winABS.set_text(status, std::join(["Stopped (exit ", std::str(std::get(stopped, 0)), ")."], ""))
          }
        }
      }

      if winABS.command_from(event, send_button) {
        if child_process == 0 {
          winABS.set_text(status, "No running program to receive input.")
        } else if child_action != "run" {
          winABS.set_text(status, "Check and Build processes do not accept program input.")
        } else {
          AVStr input_text = winABS.rich_edit_get_text(input_editor)
          if input_text == NONE {
            winABS.set_text(status, "Could not read the input text.")
          } else if windows::write_process_stdin(child_process, std::join([input_text, "\n"], "")) != true {
            winABS.set_text(status, "The running program no longer accepts input.")
          } else {
            winABS.set_text(input_editor, "")
            winABS.set_text(status, "Input sent.")
          }
        }
      }

      if winABS.command_from(event, eof_button) {
        if child_process == 0 {
          winABS.set_text(status, "No running program to close input for.")
        } else if child_action != "run" {
          winABS.set_text(status, "Check and Build processes do not accept program input.")
        } else if windows::close_process_stdin(child_process) != true {
          winABS.set_text(status, "Could not close the program input stream.")
        } else {
          winABS.set_text(status, "Input closed (EOF sent).")
        }
      }
    }

    if winABS.is_timer_event(event, window, 1) {
      if child_process != 0 {
        VTime snapshot = windows::poll_process(child_process)
        AVStr current_output = studio.process_output(std::get(snapshot, 2), std::get(snapshot, 3))
        if current_output != last_output {
          last_output = current_output
          winABS.set_text(output_editor, last_output)
        }
        if std::get(snapshot, 0) != true {
          VTime finished = windows::wait_process(child_process)
          child_process = 0
          AVStr finished_action = child_action
          child_action = ""
          winABS.kill_timer(window, 1)
          last_output = studio.process_output(std::get(finished, 1), std::get(finished, 2))
          winABS.set_text(output_editor, last_output)
          winABS.set_text(status, std::join([finished_action, " finished (exit ", std::str(std::get(finished, 0)), ")."], ""))
        }
      }
    }

    if message == windows.WM_CLOSE {
      AVBool close_window = true
      AVStr close_source = winABS.rich_edit_get_text(source_editor)
      if close_source != saved_source {
        AVInt close_answer = winABS.message_box("Save changes before closing APL Studio?", "APL Studio", windows.MB_YESNOCANCEL)
        if close_answer == windows.IDCANCEL {
          close_window = false
        } else if close_answer == windows.IDYES {
          VTime close_saved = studio.save_document(window, source_editor, source_path, false)
          if std::get(close_saved, 0) == 1 {
            source_path = std::get(close_saved, 1)
            saved_source = std::get(close_saved, 2)
          } else {
            close_window = false
            winABS.set_text(status, "Save was cancelled or failed; Studio remains open.")
          }
        }
      }
      if close_window == true {
        winABS.destroy(window)
      }
    }

    if message == windows.WM_DESTROY {
      winABS.kill_timer(window, 1)
      if child_process != 0 {
        VTime stopped = windows::terminate_process(child_process)
        child_process = 0
        child_action = ""
      }
      winABS.post_quit(0)
    }

    step = winABS.wait_callback_accelerated(callback, window, accelerators)
  } limit {
    fail "APL Studio window event loop exceeded its finite limit"
  }

  winABS.release_callback_surface(window)
  windows::retire(open_button)
  windows::retire(save_button)
  windows::retire(save_as_button)
  windows::retire(run_button)
  windows::retire(stop_button)
  windows::retire(check_button)
  windows::retire(build_button)
  windows::retire(source_label)
  windows::retire(source_editor)
  windows::retire(input_label)
  windows::retire(input_editor)
  windows::retire(send_button)
  windows::retire(eof_button)
  windows::retire(output_label)
  windows::retire(output_editor)
  windows::retire(status)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  winABS.destroy_accelerator_table(accelerators)

  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
