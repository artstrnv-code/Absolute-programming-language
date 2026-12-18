include >> winABS
include >> fs

# The first APL Studio slice. Rust Studio remains the bootstrap fallback;
# this source is the canonical editor implementation we can grow in APL.

func AVBool studio_save(anys VTime editor, AVStr path) {
  if path == "" {
    return false
  }
  AVStr source = winABS.rich_edit_get_text(editor)
  if source == NONE {
    return false
  }
  return fs::write(path, source)
}

func AVStr studio_command(AVStr action, AVStr path) {
  if action == "check" {
    return std::join(["apl.exe --check \"", path, "\""], "")
  }
  if action == "build" {
    return std::join(["cmd.exe /D /C abs.cmd build \"", path, "\""], "")
  }
  return std::join(["apl.exe run \"", path, "\""], "")
}

# Run/check through the portable APL executable and capture both output pipes.
# This intentionally stays synchronous in the first slice; an event-driven
# process runner can be introduced after the editor is self-hosted.
func anys VTime studio_execute(AVStr action, AVStr path, AVStr input_text) {
  ProcessHandle child = ProcessHandle()
  if child.start_piped("", studio_command(action, path)) != true {
    return NONE
  }
  if action == "run" {
    if child.write_stdin(std::bytes(input_text)) == NONE {
      child.close()
      return NONE
    }
  }
  if child.close_stdin() != true {
    child.close()
    return NONE
  }
  VTime result = child.collect_output(16777216, 120000)
  if result == NONE {
    child.close()
    return NONE
  }
  VTime report = [result[0], std::str(result[1]), std::str(result[2])]
  child.close()
  return report
}

func AVBool studio_layout(anys VTime window, anys VTime status, anys VTime numbers, anys VTime source, anys VTime input_pane, anys VTime output) {
  VTime size = winABS.client_size(window)
  if size == NONE {
    return false
  }
  AVInt width = std::int(size[0])
  AVInt height = std::int(size[1])
  if (width < 320) or (height < 240) {
    return false
  }

  AVInt available = height - 112
  AVInt each = available / 3
  if each < 48 {
    return false
  }
  AVInt source_height = each + (available - each * 3)
  AVInt input_y = 46 + source_height
  AVInt output_y = input_y + each + 8
  AVBool status_ok = winABS.set_bounds(status, 8, 8, width - 16, 22)
  AVBool numbers_ok = winABS.set_bounds(numbers, 8, 38, 44, source_height)
  AVBool source_ok = winABS.set_bounds(source, 60, 38, width - 68, source_height)
  AVBool input_ok = winABS.set_bounds(input_pane, 8, input_y, width - 16, each)
  AVBool output_ok = winABS.set_bounds(output, 8, output_y, width - 16, height - output_y - 8)
  return ((((status_ok and numbers_ok) and source_ok) and input_ok) and output_ok)
}

func AVBool studio_update_line_numbers(anys VTime numbers, AVStr source_text) {
  AVInt count = 1
  AVInt index = 0
  while (index < std::len(source_text)) (-1) {
    if source_text[index] == "\n" {
      count += 1
    }
    index += 1
  }
  List labels = []
  AVInt line = 1
  while (line <= count) (-1) {
    std::add(labels, std::str(line))
    line += 1
  }
  winABS.set_text(numbers, std::join(labels, "\n"))
  winABS.edit_scroll_lines(numbers, -2147483647)
  return true
}

func AVBool studio_sync_line_scroll(anys VTime numbers, anys VTime source) {
  VTime source_line = winABS.edit_first_visible_line(source)
  VTime number_line = winABS.edit_first_visible_line(numbers)
  if (source_line == NONE) or (number_line == NONE) {
    return false
  }
  AVInt delta = std::int(source_line) - std::int(number_line)
  if delta != 0 {
    winABS.edit_scroll_lines(numbers, delta)
  }
  return true
}

func AVStr studio_report(anys VTime result) {
  AVInt code = std::int(result[0])
  AVStr output = result[1]
  AVStr errors = result[2]
  AVStr report = std::join(["exit code: ", std::str(code), "\n", output], "")
  if errors != "" {
    report = std::join([report, "\n", errors], "")
  }
  return report
}

func AVBool studio_update_status(anys VTime status, AVStr path, anys VTime source) {
  VTime position = winABS.edit_caret_position(source)
  if position == NONE {
    return false
  }
  AVInt line = std::int(position[0]) + 1
  AVInt column = std::int(position[1]) + 1
  AVStr name = "Untitled.apl"
  if path != "" {
    name = path
  }
  return winABS.set_text(status, std::join(["APL Studio - ", name, "    Ln ", std::str(line), ", Col ", std::str(column)], ""))
}

# Basic lexical coloring. It deliberately colors whole-word language tokens;
# a lexer-aware pass can later distinguish strings and comments precisely.
func AVBool studio_color_words(anys VTime editor, AVStr source_text, anys VTime words, AVInt color) {
  AVInt word_index = 0
  # RichEdit searches UTF-16 code-unit offsets; allow for surrogate pairs.
  AVInt source_length = (std::len(source_text) * 2) + 1
  while (word_index < std::len(words)) (-1) {
    AVStr word = words[word_index]
    AVInt cursor = 0
    while (cursor <= source_length) (-1) {
      VTime found = winABS.rich_edit_find_text(editor, word, cursor, -1, false, true)
      if found == NONE {
        break
      }
      AVInt first = std::int(found[0])
      AVInt last = std::int(found[1])
      if (last <= first) or (first < cursor) {
        break
      }
      winABS.rich_edit_set_text_color(editor, first, last, color)
      cursor = last
    }
    word_index += 1
  }
  return true
}

func AVBool studio_highlight(anys VTime editor) {
  AVStr source_text = winABS.rich_edit_get_text(editor)
  if source_text == NONE {
    return false
  }
  if winABS.rich_edit_set_font(editor, 0, -1, "Consolas", 11) != true {
    return false
  }
  winABS.rich_edit_set_text_color(editor, 0, -1, winABS.rgb(32, 32, 32))
  List keywords = ["func", "return", "if", "else", "while", "pick", "out", "include", "class", "struct", "match", "case", "input", "using", "namespace"]
  List types = ["AVInt", "AVStr", "AVBool", "VTime", "List", "Bytes", "Str", "Bool", "NONE", "true", "false"]
  if studio_color_words(editor, source_text, keywords, winABS.rgb(35, 90, 180)) != true {
    return false
  }
  return studio_color_words(editor, source_text, types, winABS.rgb(120, 55, 155))
}

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["APL Studio requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Studio.", std::str(winABS.current_process_id())], "")
  List accelerator_entries = [
    [windows.VK_F5, 1004, 0],
    [windows.VK_F6, 1003, 0],
    [windows.VK_F7, 1006, 0],
    [windows.VK_S, 1002, windows.FCONTROL],
    [windows.VK_O, 1001, windows.FCONTROL]
  ]
  VTime accelerators = winABS.create_accelerator_table(accelerator_entries)
  if accelerators == 0 {
    return(ERR=["could not create Studio accelerators"][1])
  }
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["cannot allocate Studio callback"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL Studio (APL)", 960, 720)
  VTime menu = winABS.create_menu()
  if (window == 0) or (menu == 0) {
    if window != 0 {
      winABS.destroy(window)
    }
    if menu != 0 {
      winABS.destroy_menu(menu)
    }
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not create Studio window"][1])
  }

  winABS.append_menu_item(menu, 1001, "Open")
  winABS.append_menu_item(menu, 1002, "Save")
  winABS.append_menu_separator(menu)
  winABS.append_menu_item(menu, 1003, "Check")
  winABS.append_menu_item(menu, 1004, "Run")
  winABS.append_menu_item(menu, 1006, "Build")
  winABS.append_menu_separator(menu)
  winABS.append_menu_item(menu, 1005, "Exit")
  if winABS.attach_menu(window, menu) != true {
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["SetMenu failed"][1])
  }

  VTime status = winABS.create_label(window, "APL Studio (APL) - Untitled.apl", 8, 8, 920, 22)
  VTime numbers = winABS.create_readonly_multiline_edit(window, "1", 8, 38, 44, 360)
  VTime source = winABS.create_rich_edit(window, "AVInt std::main() {\n  out \"hello from APL Studio\"\n  return 0\n}\n", 60, 38, 860, 360)
  VTime input_pane = winABS.create_multiline_edit(window, "", 8, 406, 920, 120)
  VTime output = winABS.create_readonly_multiline_edit(window, "", 8, 534, 920, 150)
  if ((((status == 0) or (numbers == 0)) or (source == 0)) or ((input_pane == 0) or (output == 0))) {
    if status != 0 {
      winABS.destroy(status)
    }
    if source != 0 {
      winABS.destroy(source)
    }
    if numbers != 0 {
      winABS.destroy(numbers)
    }
    if input_pane != 0 {
      winABS.destroy(input_pane)
    }
    if output != 0 {
      winABS.destroy(output)
    }
    winABS.detach_menu(window)
    winABS.destroy_menu(menu)
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    winABS.destroy_accelerator_table(accelerators)
    return(ERR=["could not create Studio controls"][1])
  }

  studio_highlight(source)
  if studio_layout(window, status, numbers, source, input_pane, output) != true {
    winABS.set_text(status, "Window is too small for the Studio layout.")
  }
  studio_update_line_numbers(numbers, winABS.rich_edit_get_text(source))
  winABS.rich_edit_set_event_mask(source, windows.ENM_CHANGE + windows.ENM_SCROLL)
  AVStr current_path = ""
  AVStr filter = "APL source\0*.apl\0All files\0*.*\0"
  winABS.show(window)
  winABS.focus(source)
  studio_update_status(status, current_path, source)

  VTime editor_address = memory::where(source, 0)
  ProcessHandle child = ProcessHandle()
  AVBool process_running = false
  AVStr process_output = ""
  AVStr process_errors = ""
  AVBool process_output_done = false
  AVBool process_errors_done = false
  AVInt process_started = 0
  VTime step = winABS.wait_callback_accelerated_timeout(callback, window, accelerators, 50)
  while ((std::get(step, 0) == 1) or (std::get(step, 0) == 2)) (-1) {
    AVInt wait_status = std::int(step[0])
    if wait_status == 1 {
      VTime event = std::get(step, 1)
      AVInt message = std::int(event[1])

    if message == windows.WM_SIZE {
      if studio_layout(window, status, numbers, source, input_pane, output) != true {
        winABS.set_text(status, "Window is too small for the Studio layout.")
      }
    }

    if message == windows.WM_COMMAND {
      AVInt command = std::int(event[2])
      if command == 1001 {
        VTime selected = winABS.open_file_dialog(window, "Open APL source", filter, "", "apl")
        if selected[0] == true {
          AVStr path = selected[1]
          AVStr loaded = fs::read(path)
          if loaded == NONE {
            winABS.set_text(output, "Could not read the selected file.")
          } else {
            winABS.set_text(source, loaded)
            current_path = path
            winABS.set_text(status, std::join(["APL Studio (APL) — ", path], ""))
            studio_update_line_numbers(numbers, loaded)
            studio_highlight(source)
            winABS.focus(source)
          }
        }
      } else if command == 1002 {
        if current_path == "" {
          VTime selected = winABS.save_file_dialog(window, "Save APL source", filter, "", "apl")
          if selected[0] == true {
            current_path = selected[1]
          }
        }
        if current_path != "" {
          if studio_save(source, current_path) != true {
            winABS.set_text(output, "Could not save the source file.")
          } else {
            winABS.set_text(status, std::join(["Saved — ", current_path], ""))
          }
        }
      } else if ((command == 1003) or (command == 1004)) or (command == 1006) {
        if current_path == "" {
          VTime selected = winABS.save_file_dialog(window, "Save APL source before running", filter, "", "apl")
          if selected[0] == true {
            current_path = selected[1]
          }
        }
        if current_path == "" {
          winABS.set_text(output, "Save the source before checking or running it.")
        } else if studio_save(source, current_path) != true {
          winABS.set_text(output, "Could not save the source file.")
        } else {
          AVStr action = "check"
          AVStr label = "Checking"
          if command == 1004 {
            action = "run"
            label = "Running"
          } else if command == 1006 {
            action = "build"
            label = "Building"
          }
          winABS.set_text(status, std::join([label, " — ", current_path], ""))
          if process_running == true {
            winABS.set_text(output, "An APL process is already running.")
          } else if child.start_piped("", studio_command(action, current_path)) != true {
            winABS.set_text(output, "Could not start the APL process.")
          } else {
            AVBool started_ok = true
            if action == "run" {
              if child.write_stdin(std::bytes(winABS.rich_edit_get_text(input_pane))) == NONE {
                started_ok = false
              }
            }
            if child.close_stdin() != true {
              started_ok = false
            }
            if started_ok != true {
              child.close()
              winABS.set_text(output, "Could not prepare the APL process.")
            } else {
              process_running = true
              process_output = ""
              process_errors = ""
              process_output_done = false
              process_errors_done = false
              process_started = kernel32::GetTickCount64()
              winABS.set_text(output, "Running asynchronously...\n")
            }
          }
        }
      } else if command == 1005 {
        winABS.destroy(window)
      }
    }

    if (message == windows.WM_COMMAND) and (std::int(event[3]) == editor_address) {
      AVStr changed_source = winABS.rich_edit_get_text(source)
      if changed_source != NONE {
        studio_update_line_numbers(numbers, changed_source)
      }
      studio_sync_line_scroll(numbers, source)
      studio_highlight(source)
    }
    studio_sync_line_scroll(numbers, source)
    studio_update_status(status, current_path, source)

    if message == windows.WM_DESTROY {
      winABS.post_quit(0)
    }
    }

    if process_running == true {
      AVBool poll_error = false
      if process_output_done != true {
        VTime next_output = child.poll_stdout(65536)
        if next_output == NONE {
          poll_error = true
        } else if next_output[0] == 1 {
          process_output = std::join([process_output, std::str(next_output[1])], "")
        } else if next_output[0] == 2 {
          process_output_done = true
        }
      }
      if process_errors_done != true {
        VTime next_error = child.poll_stderr(65536)
        if next_error == NONE {
          poll_error = true
        } else if next_error[0] == 1 {
          process_errors = std::join([process_errors, std::str(next_error[1])], "")
        } else if next_error[0] == 2 {
          process_errors_done = true
        }
      }
      AVInt process_state = child.wait(0)
      if (process_state == NONE) or ((process_state != windows.WAIT_TIMEOUT) and (process_state != windows.WAIT_OBJECT_0)) {
        poll_error = true
      }
      if poll_error == true {
        process_running = false
        child.close()
        winABS.set_text(output, "The APL process failed while being polled.")
      } else if (process_state == windows.WAIT_OBJECT_0) and ((process_output_done and process_errors_done)) {
        AVInt exit_code = child.exit_code()
        if exit_code == NONE {
          process_running = false
          child.close()
          winABS.set_text(output, "The APL process returned no exit code.")
        } else {
          child.close()
          process_running = false
          AVStr report = std::join(["exit code: ", std::str(exit_code), "\n", process_output], "")
          if process_errors != "" {
            report = std::join([report, "\n", process_errors], "")
          }
          winABS.set_text(output, report)
          studio_update_status(status, current_path, source)
        }
      } else if kernel32::GetTickCount64() - process_started >= 120000 {
        process_running = false
        child.close()
        winABS.set_text(output, std::join(["The APL process timed out after 120 seconds.\n", process_output], ""))
      } else {
        winABS.set_text(output, std::join([process_output, process_errors], ""))
      }
    }
    step = winABS.wait_callback_accelerated_timeout(callback, window, accelerators, 50)
  }

  winABS.release_callback_menu_surface(window, menu)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)
  winABS.destroy_accelerator_table(accelerators)
  if std::get(step, 0) == -1 {
    return(ERR=["Studio message loop failed"][1])
  }
  return 0
}
