# High-level Windows conveniences built on explicit `windows` DLL imports.
# `windows` keeps ABI truth visible; winABS owns temporary UTF-16 buffers.

include >> windows
include >> raw_memory
include >> classes
include >> bitops
include >> gfx

AVInt winABS.PIPE_PENDING = 0
AVInt winABS.PIPE_DATA = 1
AVInt winABS.PIPE_EOF = 2

AVInt winABS.MB_OK = 0
AVInt winABS.MB_OKCANCEL = 1
AVInt winABS.MB_YESNO = 4
AVInt winABS.MB_ICONERROR = 16
AVInt winABS.MB_ICONWARNING = 48
AVInt winABS.MB_ICONINFORMATION = 64
AVInt winABS.WS_CHILD = 1073741824
AVInt winABS.WS_VISIBLE = 268435456
AVInt winABS.WS_TABSTOP = 65536
AVInt winABS.WS_VSCROLL = 2097152
AVInt winABS._BS_AUTOCHECKBOX = 3
AVInt winABS._BM_GETCHECK = 240
AVInt winABS._BM_SETCHECK = 241
AVInt winABS._BST_CHECKED = 1
AVInt winABS._CBS_DROPDOWNLIST = 3
AVInt winABS._CB_ADDSTRING = 323
AVInt winABS._CB_DELETESTRING = 324
AVInt winABS._CB_GETCOUNT = 326
AVInt winABS._CB_GETCURSEL = 327
AVInt winABS._CB_RESETCONTENT = 331
AVInt winABS._CB_SETCURSEL = 334
AVInt winABS._LBS_NOTIFY = 1
AVInt winABS._LBS_NOINTEGRALHEIGHT = 256
AVInt winABS._LB_ADDSTRING = 384
AVInt winABS._LB_DELETESTRING = 386
AVInt winABS._LB_RESETCONTENT = 388
AVInt winABS._LB_SETCURSEL = 390
AVInt winABS._LB_GETCURSEL = 392
AVInt winABS._LB_GETCOUNT = 395
AVInt winABS.CBN_SELCHANGE = 1
AVInt winABS.LBN_SELCHANGE = 1
AVInt winABS.ES_AUTOHSCROLL = 128
AVInt winABS.ES_AUTOVSCROLL = 64
AVInt winABS.ES_MULTILINE = 4
AVInt winABS.ES_READONLY = 2048
AVInt winABS.ES_PASSWORD = 32
AVInt winABS.ES_NOHIDESEL = 256
AVInt winABS.ES_WANTRETURN = 4096
AVInt winABS.WS_BORDER = 8388608
List winABS._richedit_libraries = []

class WindowConfig {
  AVStr title = "APL Window"
  AVInt width = 640
  AVInt height = 480
  AVInt x = -2147483648
  AVInt y = -2147483648
  AVInt style = 13565952
  AVInt extended_style = 0
  AVInt minimum_width = 0
  AVInt minimum_height = 0
  AVInt icon = 0
  AVInt accelerators = 0

  func anys VTime __init__() {
    return true
  }

  func anys VTime create() {
    if winABS._surface_dimensions_are_valid(self.width, self.height) != true {
      return 0
    }
    if (self.minimum_width < 0) or (self.minimum_height < 0) {
      return 0
    }
    if (((winABS._i32_is_valid(self.x) != true) or (winABS._i32_is_valid(self.y) != true)) or ((winABS._u32_is_valid(self.style) != true) or (winABS._u32_is_valid(self.extended_style) != true))) {
      return 0
    }
    VTime window = std::windows_create_window_configured(self.title, self.width, self.height, self.x, self.y, self.style, self.extended_style)
    if window <= 0 {
      return 0
    }
    if ((self.minimum_width != 0) or (self.minimum_height != 0)) and (std::windows_set_minimum_size(window, self.minimum_width, self.minimum_height) != true) {
      std::windows_destroy_window(window)
      return 0
    }
    if (self.icon != 0) and (std::windows_set_window_icon(window, self.icon) != true) {
      std::windows_destroy_window(window)
      return 0
    }
    if (self.accelerators != 0) and (std::windows_set_accelerators(window, self.accelerators) != true) {
      std::windows_destroy_window(window)
      return 0
    }
    return window
  }
}

# Editable configuration for a class registered with a queued WNDPROC
# callback. Creation stays entirely in APL's explicit User32 DLL layer.
class CallbackWindowConfig {
  AVStr class_name = ""
  AVStr title = "APL Window"
  AVInt x = -2147483648
  AVInt y = -2147483648
  AVInt width = 640
  AVInt height = 480
  AVInt style = 13565952
  AVInt extended_style = 0
  List icon = []

  func anys VTime __init__() {
    return true
  }

  func anys VTime create() {
    VTime window = winABS.create_callback_surface_configured(self.class_name, self.title, self.x, self.y, self.width, self.height, self.style, self.extended_style)
    if (window != 0) and (std::len(self.icon) != 0) {
      if winABS.set_window_icon(window, self.icon) != true {
        winABS.destroy(window)
        return 0
      }
    }
    return window
  }
}

class ControlConfig {
  AVStr class_name = "STATIC"
  AVStr text = ""
  AVInt id = 0
  AVInt x = 0
  AVInt y = 0
  AVInt width = 100
  AVInt height = 30
  AVInt style = 1342177280
  AVInt extended_style = 0
  func anys VTime __init__() {
    return true
  }

  func anys VTime create(anys VTime parent) {
    if (self.class_name == "") or (winABS._surface_dimensions_are_valid(self.width, self.height) != true) {
      return 0
    }
    return winABS.create_control_configured(parent, self.class_name, self.text, self.id, self.x, self.y, self.width, self.height, self.style, self.extended_style)
  }
}

# An anonymous byte pipe with explicit ownership of each Win32 HANDLE.
class Pipe {
  List reader = []
  List writer = []

  func anys VTime __init__() {
    return true
  }

  func AVBool open(AVBool inheritable) {
    if (std::len(self.reader) != 0) or (std::len(self.writer) != 0) {
      return false
    }
    VTime ends = winABS._open_pipe(inheritable)
    if ends == NONE {
      return false
    }
    self.reader = ends[0]
    self.writer = ends[1]
    return true
  }

  func anys VTime write(AVBytes data) {
    if std::len(self.writer) == 0 {
      return NONE
    }
    return winABS._pipe_write(self.writer, data)
  }

  func anys VTime read(AVInt capacity) {
    if std::len(self.reader) == 0 {
      return NONE
    }
    return winABS._pipe_read(self.reader, capacity)
  }

  func AVBool close_writer() {
    if std::len(self.writer) == 0 {
      return true
    }
    if kernel32::CloseHandle(self.writer) != true {
      return false
    }
    windows::retire(self.writer)
    self.writer = []
    return true
  }

  func AVBool close_reader() {
    if std::len(self.reader) == 0 {
      return true
    }
    if kernel32::CloseHandle(self.reader) != true {
      return false
    }
    windows::retire(self.reader)
    self.reader = []
    return true
  }

  func AVBool close() {
    if self.close_writer() != true {
      return false
    }
    return self.close_reader()
  }
}

# Owns both handles returned by CreateProcessW. Close explicitly after waiting.
class ProcessHandle {
  List process = []
  List thread_handle = []
  List stdin_writer = []
  List stdout_reader = []
  List stderr_reader = []
  AVInt pid = 0
  AVInt tid = 0
  AVStr directory = ""
  AVBool inherit_handles = false
  AVInt creation_flags = 0

  func anys VTime __init__() {
    return true
  }

  func AVBool start(AVStr application, AVStr command_line) {
    if (std::len(self.process) != 0) or (std::len(self.thread_handle) != 0) {
      return false
    }
    if (self.creation_flags < 0) or (self.creation_flags > 4294967295) {
      return false
    }
    VTime launched = winABS._start_process(application, command_line, self.directory, self.inherit_handles, self.creation_flags)
    if launched == NONE {
      return false
    }
    self.process = launched[0]
    self.thread_handle = launched[1]
    self.pid = launched[2]
    self.tid = launched[3]
    return true
  }

  # Three anonymous pipes; only their child ends enter the new process.
  func AVBool start_piped(AVStr application, AVStr command_line) {
    if (std::len(self.process) != 0) or (std::len(self.thread_handle) != 0) {
      return false
    }
    if (self.creation_flags < 0) or (self.creation_flags > 4294967295) {
      return false
    }
    VTime launched = winABS._start_piped_process(application, command_line, self.directory, self.creation_flags)
    if launched == NONE {
      return false
    }
    self.process = launched[0]
    self.thread_handle = launched[1]
    self.pid = launched[2]
    self.tid = launched[3]
    self.stdin_writer = launched[4]
    self.stdout_reader = launched[5]
    self.stderr_reader = launched[6]
    return true
  }

  func anys VTime write_stdin(AVBytes data) {
    if std::len(self.stdin_writer) == 0 {
      return NONE
    }
    return winABS._pipe_write(self.stdin_writer, data)
  }

  func AVBool close_stdin() {
    if std::len(self.stdin_writer) == 0 {
      return true
    }
    if winABS._close_os_handle(self.stdin_writer) != true {
      return false
    }
    self.stdin_writer = []
    return true
  }

  func anys VTime read_stdout(AVInt capacity) {
    if std::len(self.stdout_reader) == 0 {
      return NONE
    }
    return winABS._pipe_read(self.stdout_reader, capacity)
  }

  func anys VTime read_stderr(AVInt capacity) {
    if std::len(self.stderr_reader) == 0 {
      return NONE
    }
    return winABS._pipe_read(self.stderr_reader, capacity)
  }

  func anys VTime poll_stdout(AVInt capacity) {
    if std::len(self.stdout_reader) == 0 {
      return NONE
    }
    return winABS._pipe_poll(self.stdout_reader, capacity)
  }

  func anys VTime poll_stderr(AVInt capacity) {
    if std::len(self.stderr_reader) == 0 {
      return NONE
    }
    return winABS._pipe_poll(self.stderr_reader, capacity)
  }

  # After close_stdin(), drain both pipes and wait for process exit.
  # Returns [exit_code, stdout_bytes, stderr_bytes], or NONE on a limit/error.
  func anys VTime collect_output(AVInt max_bytes, AVInt timeout_ms) {
    if (std::len(self.process) == 0) or ((std::len(self.stdout_reader) == 0) or (std::len(self.stderr_reader) == 0)) {
      return NONE
    }
    if (max_bytes < 0) or (max_bytes > 1073741824) {
      return NONE
    }
    if (timeout_ms < 0) or (timeout_ms > 4294967295) {
      return NONE
    }
    VTime output_chunks = []
    VTime error_chunks = []
    AVInt output_size = 0
    AVInt error_size = 0
    AVBool output_done = false
    AVBool error_done = false
    AVBool process_done = false
    VTime started = kernel32::GetTickCount64()
    while (((output_done != true) or (error_done != true)) or (process_done != true)) (-1) {
      AVBool progressed = false
      if output_done != true {
        VTime next_output = self.poll_stdout(65536)
        if next_output == NONE {
          return NONE
        }
        if next_output[0] == 1 {
          std::add(output_chunks, next_output[1])
          output_size += std::len(next_output[1])
          progressed = true
        } else if next_output[0] == 2 {
          output_done = true
          progressed = true
        }
      }
      if error_done != true {
        VTime next_error = self.poll_stderr(65536)
        if next_error == NONE {
          return NONE
        }
        if next_error[0] == 1 {
          std::add(error_chunks, next_error[1])
          error_size += std::len(next_error[1])
          progressed = true
        } else if next_error[0] == 2 {
          error_done = true
          progressed = true
        }
      }
      if (output_size + error_size) > max_bytes {
        return NONE
      }
      if process_done != true {
        VTime state = self.wait(0)
        if state == windows.WAIT_OBJECT_0 {
          process_done = true
          progressed = true
        } else if state != windows.WAIT_TIMEOUT {
          return NONE
        }
      }
      if (((output_done != true) or (error_done != true)) or (process_done != true)) {
        if kernel32::GetTickCount64() - started >= timeout_ms {
          return NONE
        }
        if progressed != true {
          kernel32::Sleep(1)
        }
      }
    }
    VTime output_bytes = winABS._combine_bytes(output_chunks, output_size)
    VTime error_bytes = winABS._combine_bytes(error_chunks, error_size)
    if (output_bytes == NONE) or (error_bytes == NONE) {
      return NONE
    }
    return [self.exit_code(), output_bytes, error_bytes]
  }

  func anys VTime wait(AVInt milliseconds) {
    if (std::len(self.process) == 0) or ((milliseconds < 0) or (milliseconds > 4294967295)) {
      return NONE
    }
    return kernel32::WaitForSingleObject(self.process, milliseconds)
  }

  func anys VTime exit_code() {
    if std::len(self.process) == 0 {
      return NONE
    }
    return winABS.process_exit_code(self.process)
  }

  func AVBool close() {
    if self.close_stdin() != true {
      return false
    }
    if std::len(self.stdout_reader) != 0 {
      if winABS._close_os_handle(self.stdout_reader) != true {
        return false
      }
      self.stdout_reader = []
    }
    if std::len(self.stderr_reader) != 0 {
      if winABS._close_os_handle(self.stderr_reader) != true {
        return false
      }
      self.stderr_reader = []
    }
    if std::len(self.thread_handle) != 0 {
      if kernel32::CloseHandle(self.thread_handle) != true {
        return false
      }
      windows::retire(self.thread_handle)
      self.thread_handle = []
    }
    if std::len(self.process) != 0 {
      if kernel32::CloseHandle(self.process) != true {
        return false
      }
      windows::retire(self.process)
      self.process = []
    }
    return true
  }
}

# One compatible bitmap and memory DC for a complete frame. Open and close
# explicitly; callers can draw several shapes before a single presentation.
class Backbuffer {
  List window = []
  List screen = []
  List memory_dc = []
  List bitmap = []
  List previous_bitmap = []
  AVInt width = 0
  AVInt height = 0

  func anys VTime __init__() {
    return true
  }

  func AVBool open(anys VTime target, AVInt new_width, AVInt new_height) {
    if std::len(self.screen) != 0 {
      return false
    }
    if (winABS._surface_dimensions_are_valid(new_width, new_height) != true) or (user32::IsWindow(target) != true) {
      return false
    }
    VTime screen_dc = user32::GetDC(target)
    VTime drawing_dc = 0
    VTime drawing_bitmap = 0
    VTime old_bitmap = 0
    if screen_dc != 0 {
      drawing_dc = gdi32::CreateCompatibleDC(screen_dc)
    }
    if drawing_dc != 0 {
      drawing_bitmap = gdi32::CreateCompatibleBitmap(screen_dc, new_width, new_height)
    }
    if drawing_bitmap != 0 {
      old_bitmap = gdi32::SelectObject(drawing_dc, drawing_bitmap)
    }
    if old_bitmap == 0 {
      winABS._dispose_backbuffer(target, screen_dc, drawing_dc, drawing_bitmap, old_bitmap, 0, 0)
      return false
    }
    self.window = target
    self.screen = screen_dc
    self.memory_dc = drawing_dc
    self.bitmap = drawing_bitmap
    self.previous_bitmap = old_bitmap
    self.width = new_width
    self.height = new_height
    return true
  }

  func AVBool clear(AVInt color) {
    return self.fill_rect(0, 0, self.width, self.height, color)
  }

  func AVBool fill_rect(AVInt x, AVInt y, AVInt rect_width, AVInt rect_height, AVInt color) {
    if (std::len(self.screen) == 0) or (winABS._color_is_valid(color) != true) {
      return false
    }
    if ((x < 0) or (y < 0)) or ((rect_width <= 0) or (rect_height <= 0)) {
      return false
    }
    if (x > self.width - rect_width) or (y > self.height - rect_height) {
      return false
    }
    VTime brush = gdi32::CreateSolidBrush(color)
    if brush == 0 {
      return false
    }
    VTime previous = gdi32::SelectObject(self.memory_dc, brush)
    if previous == 0 {
      winABS._delete_object(brush)
      return false
    }
    AVBool filled = gdi32::PatBlt(self.memory_dc, x, y, rect_width, rect_height, windows.PATCOPY)
    AVBool restored = winABS._restore_object(self.memory_dc, previous)
    AVBool deleted = winABS._delete_object(brush)
    return (filled and restored) and deleted
  }

  func AVBool line(AVInt x1, AVInt y1, AVInt x2, AVInt y2, AVInt color, AVInt pen_width) {
    if (std::len(self.screen) == 0) or (winABS._color_is_valid(color) != true) {
      return false
    }
    if ((winABS._i32_is_valid(x1) != true) or (winABS._i32_is_valid(y1) != true)) or ((winABS._i32_is_valid(x2) != true) or (winABS._i32_is_valid(y2) != true)) {
      return false
    }
    if (pen_width <= 0) or (pen_width > 64) {
      return false
    }
    VTime pen = gdi32::CreatePen(windows.PS_SOLID, pen_width, color)
    if pen == 0 {
      return false
    }
    VTime previous = gdi32::SelectObject(self.memory_dc, pen)
    if previous == 0 {
      winABS._delete_object(pen)
      return false
    }
    AVBool moved = gdi32::MoveToEx(self.memory_dc, x1, y1, 0)
    AVBool drawn = false
    if moved == true {
      drawn = gdi32::LineTo(self.memory_dc, x2, y2)
    }
    AVBool restored = winABS._restore_object(self.memory_dc, previous)
    AVBool deleted = winABS._delete_object(pen)
    return ((moved and drawn) and restored) and deleted
  }

  func AVBool ellipse(AVInt left, AVInt top, AVInt right, AVInt bottom, AVInt fill, AVInt outline, AVInt pen_width) {
    if std::len(self.screen) == 0 {
      return false
    }
    if winABS._ellipse_is_valid([left, top, right, bottom, fill, outline, pen_width]) != true {
      return false
    }
    VTime brush = gdi32::CreateSolidBrush(fill)
    if brush == 0 {
      return false
    }
    VTime pen = gdi32::CreatePen(windows.PS_SOLID, pen_width, outline)
    if pen == 0 {
      winABS._delete_object(brush)
      return false
    }
    VTime previous_brush = gdi32::SelectObject(self.memory_dc, brush)
    if previous_brush == 0 {
      winABS._delete_object(pen)
      winABS._delete_object(brush)
      return false
    }
    VTime previous_pen = gdi32::SelectObject(self.memory_dc, pen)
    if previous_pen == 0 {
      winABS._restore_object(self.memory_dc, previous_brush)
      winABS._delete_object(pen)
      winABS._delete_object(brush)
      return false
    }
    AVBool drawn = gdi32::Ellipse(self.memory_dc, left, top, right, bottom)
    AVBool pen_restored = winABS._restore_object(self.memory_dc, previous_pen)
    AVBool brush_restored = winABS._restore_object(self.memory_dc, previous_brush)
    AVBool pen_deleted = winABS._delete_object(pen)
    AVBool brush_deleted = winABS._delete_object(brush)
    return (((drawn and pen_restored) and brush_restored) and pen_deleted) and brush_deleted
  }

  func AVBool set_pixel(AVInt x, AVInt y, AVInt color) {
    if (std::len(self.screen) == 0) or ((color < 0) or (color > 16777215)) {
      return false
    }
    if ((x < 0) or (x >= self.width)) or ((y < 0) or (y >= self.height)) {
      return false
    }
    return gdi32::SetPixel(self.memory_dc, x, y, color) != windows.CLR_INVALID
  }

  func anys VTime get_pixel(AVInt x, AVInt y) {
    if std::len(self.screen) == 0 {
      return NONE
    }
    if ((x < 0) or (x >= self.width)) or ((y < 0) or (y >= self.height)) {
      return NONE
    }
    VTime color = gdi32::GetPixel(self.memory_dc, x, y)
    if color == windows.CLR_INVALID {
      return NONE
    }
    return color
  }

  func AVBool present() {
    if std::len(self.screen) == 0 {
      return false
    }
    return gdi32::BitBlt(self.screen, 0, 0, self.width, self.height, self.memory_dc, 0, 0, windows.SRCCOPY)
  }

  func AVBool close() {
    if std::len(self.screen) == 0 {
      return false
    }
    AVBool clean = winABS._dispose_backbuffer(self.window, self.screen, self.memory_dc, self.bitmap, self.previous_bitmap, 0, 0)
    self.window = []
    self.screen = []
    self.memory_dc = []
    self.bitmap = []
    self.previous_bitmap = []
    self.width = 0
    self.height = 0
    return clean
  }
}

# Consume a target-neutral gfx frame through one Win32 backbuffer. The frame
# is validated by gfx before this adapter touches a window or a GDI handle.
@marked
@flee
func AVBool winABS.paint_gfx_frame(anys VTime window, anys VTime frame) {
  AVInt width = gfx::width(frame)
  AVInt height = gfx::height(frame)
  AVInt background = gfx::background(frame)
  VTime commands = gfx::commands(frame)
  if ((window == 0) or (width <= 0)) or ((height <= 0) or (commands == NONE)) {
    return false
  }
  if (winABS._color_is_valid(background) != true) {
    return false
  }

  Backbuffer canvas = Backbuffer()
  if canvas.open(window, width, height) != true {
    return false
  }
  AVBool valid = canvas.clear(background)
  pick(commands): command {
    if valid == true {
      if std::len(command) != 2 {
        valid = false
      } else {
        VTime raw_kind = std::get(command, 0)
        VTime payload = std::get(command, 1)
        if (raw_kind == NONE) or (payload == NONE) {
          valid = false
        } else {
          AVStr kind = std::str(raw_kind)
          if kind == "rect" {
            if std::len(payload) != 5 {
              valid = false
            } else {
              valid = canvas.fill_rect(
                std::int(std::get(payload, 0)),
                std::int(std::get(payload, 1)),
                std::int(std::get(payload, 2)),
                std::int(std::get(payload, 3)),
                std::int(std::get(payload, 4))
              )
            }
          } else if kind == "line" {
            if std::len(payload) != 6 {
              valid = false
            } else {
              valid = canvas.line(
                std::int(std::get(payload, 0)),
                std::int(std::get(payload, 1)),
                std::int(std::get(payload, 2)),
                std::int(std::get(payload, 3)),
                std::int(std::get(payload, 4)),
                std::int(std::get(payload, 5))
              )
            }
          } else if kind == "ellipse" {
            if std::len(payload) != 7 {
              valid = false
            } else {
              valid = canvas.ellipse(
                std::int(std::get(payload, 0)),
                std::int(std::get(payload, 1)),
                std::int(std::get(payload, 2)),
                std::int(std::get(payload, 3)),
                std::int(std::get(payload, 4)),
                std::int(std::get(payload, 5)),
                std::int(std::get(payload, 6))
              )
            }
          } else {
            valid = false
          }
        }
      }
    }
  }

  AVBool presented = false
  if valid == true {
    presented = canvas.present()
  }
  AVBool closed = canvas.close()
  return ((valid and presented) and closed)
}

func AVBool winABS.available() {
  return std::windows_available()
}

func AVInt winABS.last_error() {
  return kernel32::GetLastError()
}

func AVInt winABS.current_process_id() {
  return kernel32::GetCurrentProcessId()
}

@marked
@flee
func anys VTime winABS.utf16_bytes(AVStr text) {
  AVBytes utf8 = std::bytes(text)
  AVInt source_length = std::len(utf8) + 1
  if source_length > 2147483647 {
    return NONE
  }

  VTime source = memory::malloc(source_length)
  if source == NONE {
    return NONE
  }
  if memory::write(source, 0, utf8) != true {
    return NONE
  }
  if memory::write_le(source, source_length - 1, 0, 1) != true {
    return NONE
  }
  AVInt units = kernel32::MultiByteToWideChar(windows.CP_UTF8, windows.MB_ERR_INVALID_CHARS, source, source_length, 0, 0)
  if (units <= 0) or (units > 1073741823) {
    return NONE
  }
  VTime destination = memory::malloc(units * 2)
  if destination == NONE {
    return NONE
  }
  if kernel32::MultiByteToWideChar(windows.CP_UTF8, windows.MB_ERR_INVALID_CHARS, source, source_length, destination, units) != units {
    return NONE
  }
  return memory::read(destination, 0, units * 2)
}

func anys VTime winABS.wide_ptr(AVStr text) {
  VTime encoded = winABS.utf16_bytes(text)
  if encoded == NONE {
    return NONE
  }
  VTime pointer = memory::malloc(std::len(encoded))
  if pointer == NONE {
    return NONE
  }
  if memory::write(pointer, 0, encoded) != true {
    return NONE
  }
  return pointer
}

func anys VTime winABS._read_unsigned(anys VTime pointer, AVInt offset, AVInt width) {
  AVBytes encoded = memory::read(pointer, offset, width)
  AVInt value = 0
  AVInt factor = 1
  AVInt index = 0
  while (index < width) (8) {
    value += std::int(encoded[index]) * factor
    if index + 1 < width {
      factor *= 256
    }
    index += 1
  }
  return value
}

@marked
@flee
func anys VTime winABS._open_pipe(AVBool inheritable) {
  VTime read_slot = memory::malloc(8)
  VTime write_slot = memory::malloc(8)
  VTime attributes = 0
  if (read_slot == NONE) or (write_slot == NONE) {
    return NONE
  }
  if inheritable {
    attributes = memory::malloc(24)
    if attributes == NONE {
      return NONE
    }
    if (memory::write_le(attributes, 0, 24, 4) != true) or (memory::write_le(attributes, 16, 1, 4) != true) {
      return NONE
    }
  }
  if kernel32::CreatePipe(read_slot, write_slot, attributes, 0) != true {
    return NONE
  }
  AVInt raw_reader = winABS._read_unsigned(read_slot, 0, 8)
  AVInt raw_writer = winABS._read_unsigned(write_slot, 0, 8)
  VTime reader = windows::adopt_handle(raw_reader)
  VTime writer = windows::adopt_handle(raw_writer)
  return [reader, writer, raw_reader, raw_writer]
}

func AVBool winABS._close_os_handle(anys VTime handle) {
  if kernel32::CloseHandle(handle) != true {
    return false
  }
  return windows::retire(handle)
}

func AVBool winABS._close_pipe_pair(anys VTime ends) {
  if ends == NONE {
    return true
  }
  AVBool reader_closed = winABS._close_os_handle(ends[0])
  AVBool writer_closed = winABS._close_os_handle(ends[1])
  return (reader_closed == true) and (writer_closed == true)
}

func AVBool winABS._close_three_pipes(anys VTime stdin_pair, anys VTime stdout_pair, anys VTime stderr_pair) {
  AVBool stdin_closed = winABS._close_pipe_pair(stdin_pair)
  AVBool stdout_closed = winABS._close_pipe_pair(stdout_pair)
  AVBool stderr_closed = winABS._close_pipe_pair(stderr_pair)
  return ((stdin_closed == true) and (stdout_closed == true)) and (stderr_closed == true)
}

@marked
@flee
func anys VTime winABS._pipe_write(anys VTime writer, AVBytes data) {
  AVInt length = std::len(data)
  if length == 0 {
    return 0
  }
  if length > 4294967295 {
    return NONE
  }
  VTime buffer = memory::malloc(length)
  VTime count = memory::malloc(4)
  if (buffer == NONE) or (count == NONE) {
    return NONE
  }
  if memory::write(buffer, 0, data) != true {
    return NONE
  }
  if kernel32::WriteFile(writer, buffer, length, count, 0) != true {
    return NONE
  }
  return winABS._read_unsigned(count, 0, 4)
}

@marked
@flee
func anys VTime winABS._pipe_read(anys VTime reader, AVInt capacity) {
  if (capacity <= 0) or (capacity > 1048576) {
    return NONE
  }
  VTime buffer = memory::malloc(capacity)
  VTime count = memory::malloc(4)
  if (buffer == NONE) or (count == NONE) {
    return NONE
  }
  if kernel32::ReadFile(reader, buffer, capacity, count, 0) != true {
    if kernel32::GetLastError() == windows.ERROR_BROKEN_PIPE {
      return std::bytes("")
    }
    return NONE
  }
  return memory::read(buffer, 0, winABS._read_unsigned(count, 0, 4))
}

# [PIPE_PENDING | PIPE_DATA | PIPE_EOF, bytes]. Only this APL owner may read
# the handle: another reader could consume data between Peek and ReadFile.
@marked
@flee
func anys VTime winABS._pipe_poll(anys VTime reader, AVInt capacity) {
  if (capacity <= 0) or (capacity > 1048576) {
    return NONE
  }
  VTime available_slot = memory::malloc(4)
  if available_slot == NONE {
    return NONE
  }
  if kernel32::PeekNamedPipe(reader, 0, 0, 0, available_slot, 0) != true {
    if kernel32::GetLastError() == windows.ERROR_BROKEN_PIPE {
      return [2, std::bytes("")]
    }
    return NONE
  }
  AVInt available = winABS._read_unsigned(available_slot, 0, 4)
  if available == 0 {
    return [0, std::bytes("")]
  }
  if available > capacity {
    available = capacity
  }
  VTime chunk = winABS._pipe_read(reader, available)
  if chunk == NONE {
    return NONE
  }
  if std::len(chunk) == 0 {
    return [0, chunk]
  }
  return [1, chunk]
}

@marked
@flee
func anys VTime winABS._combine_bytes(anys VTime chunks, AVInt total) {
  if total == 0 {
    return std::bytes("")
  }
  VTime buffer = memory::malloc(total)
  if buffer == NONE {
    return NONE
  }
  AVInt offset = 0
  pick (chunks): chunk {
    if memory::write(buffer, offset, chunk) != true {
      return NONE
    }
    offset += std::len(chunk)
  }
  return memory::read(buffer, 0, total)
}

@marked
@flee
func anys VTime winABS.process_exit_code(anys VTime process) {
  VTime result = memory::malloc(4)
  if result == NONE {
    return NONE
  }
  if kernel32::GetExitCodeProcess(process, result) != true {
    return NONE
  }
  return winABS._read_unsigned(result, 0, 4)
}

# Command line is passed as a writable UTF-16 buffer, as CreateProcessW
# requires. An empty application name lets Windows parse argv[0] from it.
@marked
@flee
func anys VTime winABS._start_process(AVStr application, AVStr command_line, AVStr directory, AVBool inherit_handles, AVInt creation_flags) {
  if command_line == "" {
    return NONE
  }
  VTime application_ptr = 0
  if application != "" {
    application_ptr = winABS.wide_ptr(application)
    if application_ptr == NONE {
      return NONE
    }
  }
  VTime command_ptr = winABS.wide_ptr(command_line)
  VTime directory_ptr = 0
  if directory != "" {
    directory_ptr = winABS.wide_ptr(directory)
    if directory_ptr == NONE {
      return NONE
    }
  }
  VTime startup = memory::malloc(104)
  VTime information = memory::malloc(24)
  if ((command_ptr == NONE) or (startup == NONE)) or (information == NONE) {
    return NONE
  }
  if memory::write_le(startup, 0, 104, 4) != true {
    return NONE
  }
  if kernel32::CreateProcessW(application_ptr, command_ptr, 0, 0, inherit_handles, creation_flags, 0, directory_ptr, startup, information) != true {
    return NONE
  }
  VTime process = windows::adopt_handle(winABS._read_unsigned(information, 0, 8))
  VTime thread_handle = windows::adopt_handle(winABS._read_unsigned(information, 8, 8))
  AVInt pid = winABS._read_unsigned(information, 16, 4)
  AVInt tid = winABS._read_unsigned(information, 20, 4)
  return [process, thread_handle, pid, tid]
}

# STARTUPINFOEXW on x64: STARTUPINFOW (104 bytes) followed by the attribute
# list pointer. Its whitelist keeps unrelated inheritable handles out of the
# child even though CreateProcessW requires bInheritHandles=true here.
@marked
@flee
func anys VTime winABS._start_piped_process(AVStr application, AVStr command_line, AVStr directory, AVInt creation_flags) {
  if command_line == "" {
    return NONE
  }
  VTime input_pair = winABS._open_pipe(true)
  if input_pair == NONE {
    return NONE
  }
  VTime output_pair = winABS._open_pipe(true)
  if output_pair == NONE {
    winABS._close_pipe_pair(input_pair)
    return NONE
  }
  VTime error_pair = winABS._open_pipe(true)
  if error_pair == NONE {
    winABS._close_pipe_pair(input_pair)
    winABS._close_pipe_pair(output_pair)
    return NONE
  }

  AVBool ready = true
  if kernel32::SetHandleInformation(input_pair[1], windows.HANDLE_FLAG_INHERIT, 0) != true {
    ready = false
  }
  if kernel32::SetHandleInformation(output_pair[0], windows.HANDLE_FLAG_INHERIT, 0) != true {
    ready = false
  }
  if kernel32::SetHandleInformation(error_pair[0], windows.HANDLE_FLAG_INHERIT, 0) != true {
    ready = false
  }

  VTime application_ptr = 0
  VTime command_ptr = NONE
  VTime directory_ptr = 0
  VTime startup = NONE
  VTime information = NONE
  VTime size_slot = NONE
  VTime attribute_list = NONE
  VTime child_handles = NONE
  AVBool attributes_initialized = false
  if ready {
    if application != "" {
      application_ptr = winABS.wide_ptr(application)
      if application_ptr == NONE {
        ready = false
      }
    }
    command_ptr = winABS.wide_ptr(command_line)
    if command_ptr == NONE {
      ready = false
    }
    if directory != "" {
      directory_ptr = winABS.wide_ptr(directory)
      if directory_ptr == NONE {
        ready = false
      }
    }
  }
  if ready {
    startup = memory::malloc(112)
    information = memory::malloc(24)
    size_slot = memory::malloc(8)
    child_handles = memory::malloc(24)
    if (((startup == NONE) or (information == NONE)) or ((size_slot == NONE) or (child_handles == NONE))) {
      ready = false
    }
  }
  if ready {
    # The first call is expected to fail while reporting the required size.
    kernel32::InitializeProcThreadAttributeList(0, 1, 0, size_slot)
    AVInt attribute_size = winABS._read_unsigned(size_slot, 0, 8)
    if (attribute_size <= 0) or (attribute_size > 65536) {
      ready = false
    } else {
      attribute_list = memory::malloc(attribute_size)
      if attribute_list == NONE {
        ready = false
      }
    }
  }
  if ready {
    if kernel32::InitializeProcThreadAttributeList(attribute_list, 1, 0, size_slot) != true {
      ready = false
    } else {
      attributes_initialized = true
    }
  }
  if ready {
    if (((memory::write_le(child_handles, 0, input_pair[2], 8) != true) or (memory::write_le(child_handles, 8, output_pair[3], 8) != true)) or (memory::write_le(child_handles, 16, error_pair[3], 8) != true)) {
      ready = false
    }
  }
  if ready {
    if kernel32::UpdateProcThreadAttribute(attribute_list, 0, windows.PROC_THREAD_ATTRIBUTE_HANDLE_LIST, child_handles, 24, 0, 0) != true {
      ready = false
    }
  }
  if ready {
    if (((memory::write_le(startup, 0, 112, 4) != true) or (memory::write_le(startup, 60, windows.STARTF_USESTDHANDLES, 4) != true)) or ((memory::write_le(startup, 80, input_pair[2], 8) != true) or (memory::write_le(startup, 88, output_pair[3], 8) != true))) {
      ready = false
    }
    if (((memory::write_le(startup, 96, error_pair[3], 8) != true) or (memory::write_le(startup, 104, memory::where(attribute_list, 0), 8) != true))) {
      ready = false
    }
  }
  if ready {
    VTime flags = bitops::bit_or(creation_flags, windows.EXTENDED_STARTUPINFO_PRESENT)
    if kernel32::CreateProcessW(application_ptr, command_ptr, 0, 0, true, flags, 0, directory_ptr, startup, information) != true {
      ready = false
    }
  }
  if attributes_initialized {
    kernel32::DeleteProcThreadAttributeList(attribute_list)
  }
  if ready != true {
    winABS._close_three_pipes(input_pair, output_pair, error_pair)
    return NONE
  }

  VTime process = windows::adopt_handle(winABS._read_unsigned(information, 0, 8))
  VTime thread_handle = windows::adopt_handle(winABS._read_unsigned(information, 8, 8))
  AVInt pid = winABS._read_unsigned(information, 16, 4)
  AVInt tid = winABS._read_unsigned(information, 20, 4)
  winABS._close_os_handle(input_pair[0])
  winABS._close_os_handle(output_pair[1])
  winABS._close_os_handle(error_pair[1])
  return [process, thread_handle, pid, tid, input_pair[1], output_pair[0], error_pair[0]]
}

# Load a caller-owned HICON from an .ico file. Zero dimensions request the
# system's default size; the caller must detach the icon before destroying it.
@marked
@flee
func anys VTime winABS.load_icon_file(AVStr path, AVInt width, AVInt height) {
  if path == "" {
    return 0
  }
  if ((winABS._i32_is_valid(width) != true) or (winABS._i32_is_valid(height) != true)) or ((width < 0) or (height < 0)) {
    return 0
  }
  if ((width == 0) and (height != 0)) or ((width != 0) and (height == 0)) {
    return 0
  }
  VTime wide_path = winABS.wide_ptr(path)
  if wide_path == NONE {
    return 0
  }
  AVInt flags = windows.LR_LOADFROMFILE
  if width == 0 {
    flags += windows.LR_DEFAULTSIZE
  }
  return user32::LoadImageW(0, wide_path, windows.IMAGE_ICON, width, height, flags)
}

func AVBool winABS.set_window_icon(anys VTime window, anys VTime icon) {
  if (user32::IsWindow(window) != true) or (icon == 0) {
    return false
  }
  VTime address = memory::where(icon, 0)
  if (address == NONE) or (address == 0) {
    return false
  }
  user32::SendMessageW(window, windows.WM_SETICON, windows.ICON_BIG, address)
  user32::SendMessageW(window, windows.WM_SETICON, windows.ICON_SMALL, address)
  return true
}

func AVBool winABS.clear_window_icon(anys VTime window) {
  if user32::IsWindow(window) != true {
    return false
  }
  user32::SendMessageW(window, windows.WM_SETICON, windows.ICON_BIG, 0)
  user32::SendMessageW(window, windows.WM_SETICON, windows.ICON_SMALL, 0)
  return true
}

func AVBool winABS.destroy_icon(anys VTime icon) {
  if icon == 0 {
    return false
  }
  if user32::DestroyIcon(icon) != true {
    return false
  }
  return winABS._retire(icon)
}

func AVInt winABS.rgb(AVInt red, AVInt green, AVInt blue) {
  if ((red < 0) or (red > 255)) or ((green < 0) or (green > 255)) {
    return 0
  }
  if (blue < 0) or (blue > 255) {
    return 0
  }
  return red + (green * 256) + (blue * 65536)
}

func AVBool winABS._color_is_valid(AVInt color) {
  return ((color >= 0) and (color <= 4294967295))
}

func AVBool winABS._i32_is_valid(AVInt value) {
  return ((value >= -2147483648) and (value <= 2147483647))
}

func AVBool winABS._u32_is_valid(AVInt value) {
  return ((value >= 0) and (value <= 4294967295))
}

func AVBool winABS._surface_dimensions_are_valid(AVInt width, AVInt height) {
  if (width <= 0) or (height <= 0) {
    return false
  }
  return ((winABS._i32_is_valid(width)) and (winABS._i32_is_valid(height)))
}

func AVBool winABS._rectangle_is_valid(anys VTime rectangle) {
  if std::len(rectangle) != 5 {
    return false
  }
  VTime x = std::int(std::get(rectangle, 0))
  VTime y = std::int(std::get(rectangle, 1))
  VTime width = std::int(std::get(rectangle, 2))
  VTime height = std::int(std::get(rectangle, 3))
  VTime color = std::int(std::get(rectangle, 4))
  if (((x == NONE) or (y == NONE)) or ((width == NONE) or (height == NONE))) or (color == NONE) {
    return false
  }
  if (width <= 0) or (height <= 0) {
    return false
  }
  if ((((winABS._i32_is_valid(x)) and (winABS._i32_is_valid(y))) != true) or (((winABS._i32_is_valid(width)) and (winABS._i32_is_valid(height))) != true)) {
    return false
  }
  return winABS._color_is_valid(color)
}

func AVBool winABS._ellipse_is_valid(anys VTime ellipse) {
  if std::len(ellipse) != 7 {
    return false
  }
  VTime left = std::int(std::get(ellipse, 0))
  VTime top = std::int(std::get(ellipse, 1))
  VTime right = std::int(std::get(ellipse, 2))
  VTime bottom = std::int(std::get(ellipse, 3))
  VTime fill = std::int(std::get(ellipse, 4))
  VTime outline = std::int(std::get(ellipse, 5))
  VTime pen_width = std::int(std::get(ellipse, 6))
  if (((((left == NONE) or (top == NONE)) or ((right == NONE) or (bottom == NONE))) or ((fill == NONE) or (outline == NONE))) or (pen_width == NONE)) {
    return false
  }
  if (right <= left) or (bottom <= top) {
    return false
  }
  if (((((winABS._i32_is_valid(left)) and (winABS._i32_is_valid(top))) != true) or (((winABS._i32_is_valid(right)) and (winABS._i32_is_valid(bottom))) != true)) or ((pen_width < 1) or (pen_width > 64))) {
    return false
  }
  if winABS._color_is_valid(fill) != true {
    return false
  }
  return winABS._color_is_valid(outline)
}

func AVBool winABS._polygon_is_valid(anys VTime polygon) {
  if std::len(polygon) != 4 {
    return false
  }
  VTime fill = std::int(std::get(polygon, 0))
  VTime outline = std::int(std::get(polygon, 1))
  VTime pen_width = std::int(std::get(polygon, 2))
  VTime points = std::get(polygon, 3)
  if (((fill == NONE) or (outline == NONE)) or (pen_width == NONE)) {
    return false
  }
  if ((winABS._color_is_valid(fill) != true) or (winABS._color_is_valid(outline) != true)) {
    return false
  }
  if (pen_width < 1) or (pen_width > 64) {
    return false
  }
  VTime point_count = std::len(points)
  if (point_count < 3) or (point_count > 4096) {
    return false
  }
  pick(points): point {
    if std::len(point) != 2 {
      return false
    }
    VTime x = std::int(std::get(point, 0))
    VTime y = std::int(std::get(point, 1))
    if (x == NONE) or (y == NONE) {
      return false
    }
    if ((winABS._i32_is_valid(x) != true) or (winABS._i32_is_valid(y) != true)) {
      return false
    }
  }
  return true
}

func AVBool winABS._line_is_valid(anys VTime line) {
  if std::len(line) != 6 {
    return false
  }
  VTime x1 = std::int(std::get(line, 0))
  VTime y1 = std::int(std::get(line, 1))
  VTime x2 = std::int(std::get(line, 2))
  VTime y2 = std::int(std::get(line, 3))
  VTime color = std::int(std::get(line, 4))
  VTime width = std::int(std::get(line, 5))
  if (((x1 == NONE) or (y1 == NONE)) or (((x2 == NONE) or (y2 == NONE)) or ((color == NONE) or (width == NONE)))) {
    return false
  }
  if ((((winABS._i32_is_valid(x1)) and (winABS._i32_is_valid(y1))) != true) or (((winABS._i32_is_valid(x2)) and (winABS._i32_is_valid(y2))) != true)) {
    return false
  }
  if (width < 1) or (width > 64) {
    return false
  }
  return winABS._color_is_valid(color)
}

# A non-null Win32 result is an opaque APL capability. The owning Win32 API
# must release the OS object first; only then may this helper retire the APL
# capability and make later use fail deterministically.
func AVBool winABS._retire(anys VTime handle) {
  if handle == 0 {
    return true
  }
  return windows::retire(handle)
}

func AVBool winABS._release_dc(anys VTime window, anys VTime device_context) {
  if device_context == 0 {
    return true
  }
  if user32::ReleaseDC(window, device_context) == 0 {
    return false
  }
  return winABS._retire(device_context)
}

func AVBool winABS._delete_dc(anys VTime device_context) {
  if device_context == 0 {
    return true
  }
  if gdi32::DeleteDC(device_context) != true {
    return false
  }
  return winABS._retire(device_context)
}

func AVBool winABS._delete_object(anys VTime object) {
  if object == 0 {
    return true
  }
  if gdi32::DeleteObject(object) != true {
    return false
  }
  return winABS._retire(object)
}

# SelectObject returns the object which used to be selected. Returning it to
# the DC makes it active again; its temporary APL capability is then retired.
func AVBool winABS._restore_object(anys VTime device_context, anys VTime previous) {
  if previous == 0 {
    return true
  }
  if gdi32::SelectObject(device_context, previous) == 0 {
    return false
  }
  return winABS._retire(previous)
}

func AVBool winABS._dispose_backbuffer(anys VTime window, anys VTime screen, anys VTime buffer, anys VTime bitmap, anys VTime previous_bitmap, anys VTime brush, anys VTime previous_brush) {
  AVBool clean = true
  if winABS._restore_object(buffer, previous_brush) != true {
    clean = false
  }
  if winABS._delete_object(brush) != true {
    clean = false
  }
  if winABS._restore_object(buffer, previous_bitmap) != true {
    clean = false
  }
  if winABS._delete_object(bitmap) != true {
    clean = false
  }
  if winABS._delete_dc(buffer) != true {
    clean = false
  }
  if winABS._release_dc(window, screen) != true {
    clean = false
  }
  return clean
}

# The User32 STATIC class makes a first top-level surface possible without a
# custom WNDPROC. It is deliberately a bootstrap surface, not the final
# callback-driven window abstraction.
@marked
@flee
func anys VTime winABS.create_surface(AVStr title, AVInt width, AVInt height) {
  if winABS._surface_dimensions_are_valid(width, height) != true {
    return 0
  }
  VTime class_name = winABS.wide_ptr("STATIC")
  VTime caption = winABS.wide_ptr(title)
  if (class_name == NONE) or (caption == NONE) {
    return 0
  }
  return user32::CreateWindowExW(0, class_name, caption, windows.WS_OVERLAPPEDWINDOW, windows.CW_USEDEFAULT, windows.CW_USEDEFAULT, width, height, 0, 0, 0, 0)
}

# Register a custom WNDCLASSEXW with a runtime-owned WNDPROC callback. The
# temporary native structure and class-name buffer are scoped to this call;
# Windows copies the class registration data, while the callback stays owned
# by the caller until the class is unregistered.
@marked
@flee
func AVBool winABS.register_window_class(AVStr class_name, anys VTime callback) {
  if class_name == "" {
    return false
  }
  VTime callback_address = memory::where(callback, 0)
  VTime module = kernel32::GetModuleHandleW(0)
  VTime module_address = memory::where(module, 0)
  if (((callback_address == NONE) or (callback_address == 0)) or ((module == 0) or (module_address == NONE))) {
    return false
  }

  VTime class_name_pointer = winABS.wide_ptr(class_name)
  if class_name_pointer == NONE {
    return false
  }
  VTime class_name_address = memory::where(class_name_pointer, 0)
  VTime window_class = memory::malloc(80)
  if (((class_name_pointer == NONE) or (class_name_address == NONE)) or (window_class == NONE)) {
    return false
  }

  if memory::write_le(window_class, 0, 80, 4) != true {
    return false
  }
  if memory::write_le(window_class, 4, 3, 4) != true {
    return false
  }
  if memory::write_le(window_class, 8, callback_address, 8) != true {
    return false
  }
  if memory::write_le(window_class, 16, 0, 4) != true {
    return false
  }
  if memory::write_le(window_class, 20, 0, 4) != true {
    return false
  }
  if memory::write_le(window_class, 24, module_address, 8) != true {
    return false
  }
  if memory::write_le(window_class, 32, 0, 8) != true {
    return false
  }
  if memory::write_le(window_class, 40, 0, 8) != true {
    return false
  }
  if memory::write_le(window_class, 48, windows.COLOR_WINDOW + 1, 8) != true {
    return false
  }
  if memory::write_le(window_class, 56, 0, 8) != true {
    return false
  }
  if memory::write_le(window_class, 64, class_name_address, 8) != true {
    return false
  }
  if memory::write_le(window_class, 72, 0, 8) != true {
    return false
  }

  return user32::RegisterClassExW(window_class) != 0
}

@marked
@flee
func anys VTime winABS.create_callback_surface_configured(AVStr class_name, AVStr title, AVInt x, AVInt y, AVInt width, AVInt height, AVInt style, AVInt extended_style) {
  if (class_name == "") or (winABS._surface_dimensions_are_valid(width, height) != true) {
    return 0
  }
  if (((winABS._i32_is_valid(x) != true) or (winABS._i32_is_valid(y) != true)) or ((winABS._u32_is_valid(style) != true) or (winABS._u32_is_valid(extended_style) != true))) {
    return 0
  }
  VTime wide_class = winABS.wide_ptr(class_name)
  VTime caption = winABS.wide_ptr(title)
  if (wide_class == NONE) or (caption == NONE) {
    return 0
  }
  VTime module = kernel32::GetModuleHandleW(0)
  if module == 0 {
    return 0
  }
  return user32::CreateWindowExW(extended_style, wide_class, caption, style, x, y, width, height, 0, 0, module, 0)
}

func anys VTime winABS.create_callback_surface(AVStr class_name, AVStr title, AVInt width, AVInt height) {
  return winABS.create_callback_surface_configured(class_name, title, windows.CW_USEDEFAULT, windows.CW_USEDEFAULT, width, height, windows.WS_OVERLAPPEDWINDOW, 0)
}

@marked
@flee
func AVBool winABS.unregister_window_class(AVStr class_name) {
  if class_name == "" {
    return false
  }
  VTime wide_class = winABS.wide_ptr(class_name)
  if wide_class == NONE {
    return false
  }
  VTime module = kernel32::GetModuleHandleW(0)
  return user32::UnregisterClassW(wide_class, module)
}

@marked
@flee
func AVInt winABS.message_box(AVStr text, AVStr caption, AVInt kind) {
  VTime wide_text = winABS.wide_ptr(text)
  if wide_text == NONE {
    return 0
  }
  VTime wide_caption = winABS.wide_ptr(caption)
  if wide_caption == NONE {
    return 0
  }
  return user32::MessageBoxW(0, wide_text, wide_caption, kind)
}

func AVBool winABS.show(anys VTime window) {
  VTime shown = user32::ShowWindow(window, windows.SW_SHOW)
  VTime updated = user32::UpdateWindow(window)
  return (shown or updated)
}

# Put WM_QUIT into the current thread's message queue with a checked I32 exit
# code. This keeps ordinary callback examples out of the raw User32 layer.
func AVBool winABS.post_quit(AVInt exit_code) {
  if winABS._i32_is_valid(exit_code) != true {
    return false
  }
  user32::PostQuitMessage(exit_code)
  return true
}

func AVBool winABS.destroy(anys VTime window) {
  if user32::DestroyWindow(window) != true {
    return false
  }
  return winABS._retire(window)
}

# Destroy a callback-created surface if it is still live; otherwise revoke the
# stale HWND capability left after Windows has already delivered WM_DESTROY.
func AVBool winABS.release_callback_surface(anys VTime window) {
  if window == 0 {
    return true
  }
  if user32::IsWindow(window) == true {
    return winABS.destroy(window)
  }
  return winABS._retire(window)
}

# Release a callback surface and a menu attached to it. Windows destroys an
# attached HMENU with its owner window, so test the menu before releasing its
# APL capability to avoid a second DestroyMenu call.
func AVBool winABS.release_callback_menu_surface(anys VTime window, anys VTime menu) {
  AVBool clean = true
  if user32::IsWindow(window) == true {
    if winABS.detach_menu(window) != true {
      return false
    }
    if winABS.destroy(window) != true {
      clean = false
    }
  } else {
    if winABS._retire(window) != true {
      clean = false
    }
  }

  if user32::IsMenu(menu) == true {
    if winABS.destroy_menu(menu) != true {
      clean = false
    }
  } else {
    if winABS._retire(menu) != true {
      clean = false
    }
  }
  return clean
}

# Create one of the common built-in child controls without making applications
# repeat the Win32 class name and child/visible style bits.
@marked
@flee
func anys VTime winABS._create_child(anys VTime parent, AVStr class_name, AVStr text, AVInt style, AVInt x, AVInt y, AVInt width, AVInt height) {
  if user32::IsWindow(parent) != true {
    return 0
  }
  if winABS._surface_dimensions_are_valid(width, height) != true {
    return 0
  }
  VTime wide_class = winABS.wide_ptr(class_name)
  if wide_class == NONE {
    return 0
  }
  VTime wide_text = winABS.wide_ptr(text)
  if wide_text == NONE {
    return 0
  }
  return user32::CreateWindowExW(0, wide_class, wide_text, style, x, y, width, height, parent, 0, 0, 0)
}

# Create an editable child control with its Win32 ID. The DLL Ptr contract
# deliberately rejects an arbitrary integer in CreateWindowExW's HMENU slot,
# so set GWLP_ID on the newly created child and verify the result.
@marked
@flee
func anys VTime winABS.create_control_configured(anys VTime parent, AVStr class_name, AVStr text, AVInt identifier, AVInt x, AVInt y, AVInt width, AVInt height, AVInt style, AVInt extended_style) {
  if (class_name == "") or (user32::IsWindow(parent) != true) {
    return 0
  }
  if ((identifier < 0) or (identifier > 65535)) or (winABS._surface_dimensions_are_valid(width, height) != true) {
    return 0
  }
  if (((winABS._i32_is_valid(x) != true) or (winABS._i32_is_valid(y) != true)) or ((winABS._u32_is_valid(style) != true) or (winABS._u32_is_valid(extended_style) != true))) {
    return 0
  }
  VTime wide_class = winABS.wide_ptr(class_name)
  VTime wide_text = winABS.wide_ptr(text)
  if (wide_class == NONE) or (wide_text == NONE) {
    return 0
  }
  VTime module = kernel32::GetModuleHandleW(0)
  if module == 0 {
    return 0
  }
  VTime control = user32::CreateWindowExW(extended_style, wide_class, wide_text, style, x, y, width, height, parent, 0, module, 0)
  if control == 0 {
    return 0
  }
  if identifier != 0 {
    user32::SetWindowLongPtrW(control, windows.GWLP_ID, identifier)
    if user32::GetWindowLongPtrW(control, windows.GWLP_ID) != identifier {
      winABS.destroy(control)
      return 0
    }
  }
  return control
}

func anys VTime winABS.create_label(anys VTime parent, AVStr text, AVInt x, AVInt y, AVInt width, AVInt height) {
  return winABS._create_child(parent, "STATIC", text, winABS.WS_CHILD + winABS.WS_VISIBLE, x, y, width, height)
}

func anys VTime winABS.create_button(anys VTime parent, AVStr text, AVInt x, AVInt y, AVInt width, AVInt height) {
  return winABS._create_child(parent, "BUTTON", text, winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP, x, y, width, height)
}

func anys VTime winABS.create_checkbox(anys VTime parent, AVStr text, AVInt x, AVInt y, AVInt width, AVInt height) {
  return winABS._create_child(parent, "BUTTON", text, winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP + winABS._BS_AUTOCHECKBOX, x, y, width, height)
}

func AVBool winABS.is_checked(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  return user32::SendMessageW(control, winABS._BM_GETCHECK, 0, 0) == winABS._BST_CHECKED
}

func AVBool winABS.set_checked(anys VTime control, AVBool checked) {
  if user32::IsWindow(control) != true {
    return false
  }
  AVInt requested = 0
  if checked == true {
    requested = winABS._BST_CHECKED
  }
  user32::SendMessageW(control, winABS._BM_SETCHECK, requested, 0)
  return user32::SendMessageW(control, winABS._BM_GETCHECK, 0, 0) == requested
}

func anys VTime winABS.create_dropdown(anys VTime parent, AVInt x, AVInt y, AVInt width, AVInt height) {
  AVInt style = winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP + winABS.WS_VSCROLL + winABS._CBS_DROPDOWNLIST
  return winABS._create_child(parent, "COMBOBOX", "", style, x, y, width, height)
}

@marked
@flee
func AVInt winABS._add_control_string(anys VTime control, AVInt message, AVStr text) {
  if user32::IsWindow(control) != true {
    return -1
  }
  VTime wide_text = winABS.wide_ptr(text)
  if wide_text == NONE {
    return -1
  }
  VTime text_address = memory::where(wide_text, 0)
  if (text_address == NONE) or (text_address == 0) {
    return -1
  }
  return user32::SendMessageW(control, message, 0, text_address)
}

func AVInt winABS.dropdown_add_item(anys VTime control, AVStr text) {
  return winABS._add_control_string(control, winABS._CB_ADDSTRING, text)
}

func AVInt winABS.dropdown_count(anys VTime control) {
  if user32::IsWindow(control) != true {
    return -1
  }
  return user32::SendMessageW(control, winABS._CB_GETCOUNT, 0, 0)
}

func AVBool winABS.dropdown_delete_item(anys VTime control, AVInt index) {
  if user32::IsWindow(control) != true {
    return false
  }
  if (index < 0) or (winABS._i32_is_valid(index) != true) {
    return false
  }
  return user32::SendMessageW(control, winABS._CB_DELETESTRING, index, 0) != -1
}

func AVBool winABS.dropdown_clear(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  user32::SendMessageW(control, winABS._CB_RESETCONTENT, 0, 0)
  return winABS.dropdown_count(control) == 0
}

func AVInt winABS.dropdown_selection(anys VTime control) {
  if user32::IsWindow(control) != true {
    return -1
  }
  return user32::SendMessageW(control, winABS._CB_GETCURSEL, 0, 0)
}

func AVBool winABS.dropdown_select(anys VTime control, AVInt index) {
  if user32::IsWindow(control) != true {
    return false
  }
  if (index < -1) or (winABS._i32_is_valid(index) != true) {
    return false
  }
  VTime native_index = index
  if index == -1 {
    native_index = 4294967295
  }
  user32::SendMessageW(control, winABS._CB_SETCURSEL, native_index, 0)
  return winABS.dropdown_selection(control) == index
}

func anys VTime winABS.create_list_box(anys VTime parent, AVInt x, AVInt y, AVInt width, AVInt height) {
  AVInt style = winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP + winABS.WS_VSCROLL + winABS.WS_BORDER + winABS._LBS_NOTIFY + winABS._LBS_NOINTEGRALHEIGHT
  return winABS._create_child(parent, "LISTBOX", "", style, x, y, width, height)
}

func AVInt winABS.list_box_add_item(anys VTime control, AVStr text) {
  return winABS._add_control_string(control, winABS._LB_ADDSTRING, text)
}

func AVInt winABS.list_box_count(anys VTime control) {
  if user32::IsWindow(control) != true {
    return -1
  }
  return user32::SendMessageW(control, winABS._LB_GETCOUNT, 0, 0)
}

func AVBool winABS.list_box_delete_item(anys VTime control, AVInt index) {
  if user32::IsWindow(control) != true {
    return false
  }
  if (index < 0) or (winABS._i32_is_valid(index) != true) {
    return false
  }
  return user32::SendMessageW(control, winABS._LB_DELETESTRING, index, 0) != -1
}

func AVBool winABS.list_box_clear(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  user32::SendMessageW(control, winABS._LB_RESETCONTENT, 0, 0)
  return winABS.list_box_count(control) == 0
}

func AVInt winABS.list_box_selection(anys VTime control) {
  if user32::IsWindow(control) != true {
    return -1
  }
  return user32::SendMessageW(control, winABS._LB_GETCURSEL, 0, 0)
}

func AVBool winABS.list_box_select(anys VTime control, AVInt index) {
  if user32::IsWindow(control) != true {
    return false
  }
  if (index < -1) or (winABS._i32_is_valid(index) != true) {
    return false
  }
  VTime native_index = index
  if index == -1 {
    native_index = 4294967295
  }
  user32::SendMessageW(control, winABS._LB_SETCURSEL, native_index, 0)
  return winABS.list_box_selection(control) == index
}

func anys VTime winABS._command_parameters(anys VTime event) {
  if std::len(event) != 4 {
    return NONE
  }
  if std::int(std::get(event, 1)) != windows.WM_COMMAND {
    return NONE
  }
  VTime parameters = std::int(std::get(event, 2))
  if parameters == NONE {
    return NONE
  }
  if (parameters < 0) or (parameters > 4294967295) {
    return NONE
  }
  return parameters
}

func AVInt winABS.command_identifier(anys VTime event) {
  VTime parameters = winABS._command_parameters(event)
  if parameters == NONE {
    return -1
  }
  VTime notification = std::int(parameters / 65536)
  return parameters - (notification * 65536)
}

func AVInt winABS.command_notification(anys VTime event) {
  VTime parameters = winABS._command_parameters(event)
  if parameters == NONE {
    return -1
  }
  return std::int(parameters / 65536)
}

func anys VTime winABS.command_source_address(anys VTime event) {
  if winABS._command_parameters(event) == NONE {
    return NONE
  }
  return std::int(std::get(event, 3))
}

func AVBool winABS.command_from(anys VTime event, anys VTime control) {
  VTime source = winABS.command_source_address(event)
  if (source == NONE) or (source == 0) {
    return false
  }
  VTime address = memory::where(control, 0)
  if (address == NONE) or (address == 0) {
    return false
  }
  return source == address
}

func AVBool winABS.command_matches(anys VTime event, anys VTime control, AVInt notification) {
  if winABS.command_from(event, control) != true {
    return false
  }
  return winABS.command_notification(event) == notification
}

func AVBool winABS.is_menu_command(anys VTime event, AVInt identifier) {
  if (identifier < 0) or (identifier > 65535) {
    return false
  }
  if winABS.command_source_address(event) != 0 {
    return false
  }
  return (winABS.command_identifier(event) == identifier) and (winABS.command_notification(event) == 0)
}

func AVBool winABS.is_accelerator_command(anys VTime event, AVInt identifier) {
  if (identifier < 0) or (identifier > 65535) {
    return false
  }
  if winABS.command_source_address(event) != 0 {
    return false
  }
  return (winABS.command_identifier(event) == identifier) and (winABS.command_notification(event) == 1)
}

func anys VTime winABS.create_edit(anys VTime parent, AVStr initial_text, AVInt x, AVInt y, AVInt width, AVInt height) {
  return winABS._create_child(parent, "EDIT", initial_text, winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP + winABS.ES_AUTOHSCROLL, x, y, width, height)
}

func anys VTime winABS.create_multiline_edit(anys VTime parent, AVStr initial_text, AVInt x, AVInt y, AVInt width, AVInt height) {
  return winABS._create_child(parent, "EDIT", initial_text, winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP + winABS.WS_VSCROLL + winABS.ES_MULTILINE + winABS.ES_AUTOVSCROLL, x, y, width, height)
}

@marked
@flee
func AVBool winABS._ensure_richedit() {
  if std::len(winABS._richedit_libraries) > 0 {
    return true
  }
  VTime library_name = winABS.wide_ptr("Msftedit.dll")
  if library_name == NONE {
    return false
  }
  VTime library = kernel32::LoadLibraryW(library_name)
  if library == 0 {
    return false
  }
  # Keep Msftedit loaded for the process lifetime so every RichEdit window
  # remains backed by valid code until Windows destroys the control.
  std::add(winABS._richedit_libraries, library)
  return true
}

@marked
@flee
func anys VTime winABS.create_rich_edit(anys VTime parent, AVStr initial_text, AVInt x, AVInt y, AVInt width, AVInt height) {
  if user32::IsWindow(parent) != true {
    return 0
  }
  if winABS._surface_dimensions_are_valid(width, height) != true {
    return 0
  }
  if winABS._ensure_richedit() != true {
    return 0
  }
  VTime class_name = winABS.wide_ptr("RICHEDIT50W")
  if class_name == NONE {
    return 0
  }
  VTime wide_text = winABS.wide_ptr(initial_text)
  if wide_text == NONE {
    return 0
  }
  AVInt style = winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP + winABS.WS_VSCROLL + winABS.WS_BORDER + winABS.ES_MULTILINE + winABS.ES_AUTOVSCROLL + winABS.ES_NOHIDESEL + winABS.ES_WANTRETURN
  return user32::CreateWindowExW(0, class_name, wide_text, style, x, y, width, height, parent, 0, 0, 0)
}

func anys VTime winABS.create_readonly_multiline_edit(anys VTime parent, AVStr initial_text, AVInt x, AVInt y, AVInt width, AVInt height) {
  return winABS._create_child(parent, "EDIT", initial_text, winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_VSCROLL + winABS.ES_MULTILINE + winABS.ES_AUTOVSCROLL + winABS.ES_READONLY, x, y, width, height)
}

func anys VTime winABS.create_password_edit(anys VTime parent, AVStr initial_text, AVInt x, AVInt y, AVInt width, AVInt height) {
  return winABS._create_child(parent, "EDIT", initial_text, winABS.WS_CHILD + winABS.WS_VISIBLE + winABS.WS_TABSTOP + winABS.ES_AUTOHSCROLL + winABS.ES_PASSWORD, x, y, width, height)
}

func AVBool winABS.set_enabled(anys VTime control, AVBool enabled) {
  if user32::IsWindow(control) != true {
    return false
  }
  user32::EnableWindow(control, enabled)
  return user32::IsWindowEnabled(control) == enabled
}

func AVBool winABS.focus(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  user32::SetFocus(control)
  return user32::GetFocus() == control
}

func AVBool winABS.capture_mouse(anys VTime window) {
  if (window == 0) or (user32::IsWindow(window) != true) {
    return false
  }
  user32::SetCapture(window)
  return user32::GetCapture() == window
}

func AVBool winABS.release_mouse_capture(anys VTime window) {
  if (window == 0) or (user32::IsWindow(window) != true) {
    return false
  }
  if user32::GetCapture() != window {
    return false
  }
  return user32::ReleaseCapture()
}

func AVBool winABS.set_visible(anys VTime window, AVBool visible) {
  if user32::IsWindow(window) != true {
    return false
  }
  if visible == true {
    user32::ShowWindow(window, windows.SW_SHOW)
  } else {
    user32::ShowWindow(window, 0)
  }
  return user32::IsWindowVisible(window) == visible
}

func anys VTime winABS.create_menu() {
  return user32::CreateMenu()
}

@marked
@flee
func AVBool winABS.append_menu_item(anys VTime menu, AVInt identifier, AVStr label) {
  if (identifier < 1) or (identifier > 65535) {
    return false
  }
  VTime text = winABS.wide_ptr(label)
  if text == NONE {
    return false
  }
  return user32::AppendMenuW(menu, windows.MF_STRING, identifier, text)
}

# Add a command to a menu that is already attached to a window and refresh
# its menu bar immediately.
func AVBool winABS.add_menu_item(anys VTime window, anys VTime menu, AVInt identifier, AVStr label) {
  if (user32::IsWindow(window) != true) or (user32::IsMenu(menu) != true) {
    return false
  }
  if winABS.append_menu_item(menu, identifier, label) != true {
    return false
  }
  return user32::DrawMenuBar(window)
}

func AVBool winABS.append_menu_separator(anys VTime menu) {
  return user32::AppendMenuW(menu, windows.MF_SEPARATOR, 0, 0)
}

func AVBool winABS.attach_menu(anys VTime window, anys VTime menu) {
  if user32::IsWindow(window) != true {
    return false
  }
  if user32::IsMenu(menu) != true {
    return false
  }
  if user32::SetMenu(window, menu) != true {
    return false
  }
  return user32::DrawMenuBar(window)
}

func AVBool winABS.set_menu_item_enabled(anys VTime window, anys VTime menu, AVInt identifier, AVBool enabled) {
  if ((user32::IsWindow(window) != true) or (user32::IsMenu(menu) != true)) or ((identifier < 1) or (identifier > 65535)) {
    return false
  }
  AVInt flags = windows.MF_BYCOMMAND
  if enabled != true {
    flags += windows.MF_GRAYED
  }
  VTime previous = user32::EnableMenuItem(menu, identifier, flags)
  if previous == 4294967295 {
    return false
  }
  return user32::DrawMenuBar(window)
}

func AVBool winABS.set_menu_item_checked(anys VTime window, anys VTime menu, AVInt identifier, AVBool checked) {
  if ((user32::IsWindow(window) != true) or (user32::IsMenu(menu) != true)) or ((identifier < 1) or (identifier > 65535)) {
    return false
  }
  AVInt flags = windows.MF_BYCOMMAND + windows.MF_UNCHECKED
  if checked == true {
    flags += windows.MF_CHECKED
  }
  VTime previous = user32::CheckMenuItem(menu, identifier, flags)
  if previous == 4294967295 {
    return false
  }
  return user32::DrawMenuBar(window)
}

func AVBool winABS.detach_menu(anys VTime window) {
  if user32::SetMenu(window, 0) != true {
    return false
  }
  return user32::DrawMenuBar(window)
}

func AVBool winABS.destroy_menu(anys VTime menu) {
  if user32::DestroyMenu(menu) != true {
    return false
  }
  return winABS._retire(menu)
}

func AVBool winABS._accelerator_modifiers_are_valid(AVInt modifiers) {
  if (modifiers == 0) or (modifiers == 2) {
    return true
  }
  if (modifiers == 4) or (modifiers == 6) {
    return true
  }
  if (modifiers == 8) or (modifiers == 10) {
    return true
  }
  if (modifiers == 12) or (modifiers == 14) {
    return true
  }
  if (modifiers == 16) or (modifiers == 18) {
    return true
  }
  if (modifiers == 20) or (modifiers == 22) {
    return true
  }
  if (modifiers == 24) or (modifiers == 26) {
    return true
  }
  return (modifiers == 28) or (modifiers == 30)
}

# Create a native accelerator table from [virtual_key, command_id, modifiers]
# records. The runtime copies the packed ACCEL array, so its scoped memory can
# be reclaimed as soon as CreateAcceleratorTableW returns.
@marked
@flee
func anys VTime winABS.create_accelerator_table(anys VTime entries) {
  AVInt count = std::len(entries)
  if (count < 1) or (count > 4096) {
    return NONE
  }
  VTime packed_entries = memory::malloc(count * 6)
  if packed_entries == NONE {
    return NONE
  }

  AVInt index = 0
  while (index < count) (-1) {
    VTime entry = std::get(entries, index)
    if std::len(entry) != 3 {
      return NONE
    }
    AVInt key = std::int(std::get(entry, 0))
    AVInt command = std::int(std::get(entry, 1))
    AVInt modifiers = std::int(std::get(entry, 2))
    if ((key == NONE) or (command == NONE)) or (modifiers == NONE) {
      return NONE
    }
    if ((key < 1) or (key > 65535)) or ((command < 1) or (command > 65535)) {
      return NONE
    }
    if winABS._accelerator_modifiers_are_valid(modifiers) != true {
      return NONE
    }

    AVInt offset = index * 6
    AVInt flags = windows.FVIRTKEY + modifiers
    AVBool flags_written = memory::write_le(packed_entries, offset, flags, 1)
    AVBool padding_written = memory::write_le(packed_entries, offset + 1, 0, 1)
    AVBool key_written = memory::write_le(packed_entries, offset + 2, key, 2)
    AVBool command_written = memory::write_le(packed_entries, offset + 4, command, 2)
    if (((flags_written != true) or (padding_written != true)) or (key_written != true)) or (command_written != true) {
      return NONE
    }
    index += 1
  }

  return user32::CreateAcceleratorTableW(packed_entries, count)
}

func AVBool winABS.destroy_accelerator_table(anys VTime table) {
  if table == 0 {
    return false
  }
  if user32::DestroyAcceleratorTable(table) != true {
    return false
  }
  return winABS._retire(table)
}

# Common File Dialogs use OPENFILENAMEW, whose x64 layout and output buffer
# remain private to this wrapper. `filter` contains description/pattern pairs
# separated by `\0`; wide_ptr adds the final terminator.
@marked
@flee
func anys VTime winABS._file_dialog(anys VTime owner, AVStr title, AVStr filter, AVStr initial_dir, AVStr default_ext, AVBool saving) {
  VTime file_buffer = memory::malloc(65536)
  VTime structure = memory::malloc(152)
  if (file_buffer == NONE) or (structure == NONE) {
    return [false, NONE, -1]
  }
  VTime filter_buffer = winABS.wide_ptr(filter)
  VTime title_buffer = winABS.wide_ptr(title)
  VTime extension_buffer = 0
  if default_ext != "" {
    extension_buffer = winABS.wide_ptr(default_ext)
  }
  VTime directory_buffer = 0
  if initial_dir != "" {
    directory_buffer = winABS.wide_ptr(initial_dir)
  }
  if (((filter_buffer == NONE) or (title_buffer == NONE)) or (((initial_dir != "") and (directory_buffer == NONE)) or ((default_ext != "") and (extension_buffer == NONE)))) {
    return [false, NONE, -1]
  }
  VTime file_address = memory::where(file_buffer, 0)
  VTime filter_address = memory::where(filter_buffer, 0)
  VTime title_address = memory::where(title_buffer, 0)
  VTime extension_address = 0
  if extension_buffer != 0 {
    extension_address = memory::where(extension_buffer, 0)
  }
  VTime directory_address = 0
  if directory_buffer != 0 {
    directory_address = memory::where(directory_buffer, 0)
  }
  VTime owner_address = 0
  if owner != 0 {
    owner_address = memory::where(owner, 0)
  }
  if ((((((file_address == NONE) or (filter_address == NONE)) or (title_address == NONE)) or ((directory_buffer != 0) and (directory_address == NONE))) or ((extension_buffer != 0) and (extension_address == NONE))) or ((owner != 0) and (owner_address == NONE))) {
    return [false, NONE, -1]
  }

  # Clear every field first. OPENFILENAMEW is 152 bytes on the supported x64 ABI.
  memory::write_le(structure, 0, 0, 8)
  memory::write_le(structure, 8, 0, 8)
  memory::write_le(structure, 16, 0, 8)
  memory::write_le(structure, 24, 0, 8)
  memory::write_le(structure, 32, 0, 8)
  memory::write_le(structure, 40, 0, 8)
  memory::write_le(structure, 48, 0, 8)
  memory::write_le(structure, 56, 0, 8)
  memory::write_le(structure, 64, 0, 8)
  memory::write_le(structure, 72, 0, 8)
  memory::write_le(structure, 80, 0, 8)
  memory::write_le(structure, 88, 0, 8)
  memory::write_le(structure, 96, 0, 8)
  memory::write_le(structure, 104, 0, 8)
  memory::write_le(structure, 112, 0, 8)
  memory::write_le(structure, 120, 0, 8)
  memory::write_le(structure, 128, 0, 8)
  memory::write_le(structure, 136, 0, 8)
  memory::write_le(structure, 144, 0, 8)
  memory::write_le(structure, 0, 152, 4)
  memory::write_le(structure, 8, owner_address, 8)
  memory::write_le(structure, 24, filter_address, 8)
  memory::write_le(structure, 44, 1, 4)
  memory::write_le(structure, 48, file_address, 8)
  memory::write_le(structure, 56, 32768, 4)
  memory::write_le(structure, 80, directory_address, 8)
  memory::write_le(structure, 88, title_address, 8)
  memory::write_le(structure, 104, extension_address, 8)
  AVInt flags = windows.OFN_EXPLORER + windows.OFN_NOCHANGEDIR + windows.OFN_PATHMUSTEXIST
  if saving == true {
    flags += windows.OFN_OVERWRITEPROMPT
  } else {
    flags += windows.OFN_FILEMUSTEXIST
  }
  memory::write_le(structure, 96, flags, 4)
  if memory::write_le(file_buffer, 0, 0, 2) != true {
    return [false, NONE, -1]
  }

  AVBool selected = false
  if saving == true {
    selected = comdlg32::GetSaveFileNameW(structure)
  } else {
    selected = comdlg32::GetOpenFileNameW(structure)
  }
  if selected != true {
    return [false, NONE, comdlg32::CommDlgExtendedError()]
  }

  VTime encoded = memory::read(file_buffer, 0, 65536)
  if encoded == NONE {
    return [false, NONE, -1]
  }
  AVInt units = 0
  while (units < 32768) (-1) {
    AVInt offset = units * 2
    AVInt character = std::int(encoded[offset]) + (std::int(encoded[offset + 1]) * 256)
    if character == 0 {
      break
    }
    units += 1
  }
  if units == 32768 {
    return [false, NONE, -1]
  }
  return [true, winABS._decode_utf16(encoded, units), 0]
}

func anys VTime winABS.open_file_dialog(anys VTime owner, AVStr title, AVStr filter, AVStr initial_dir, AVStr default_ext) {
  return winABS._file_dialog(owner, title, filter, initial_dir, default_ext, false)
}

func anys VTime winABS.save_file_dialog(anys VTime owner, AVStr title, AVStr filter, AVStr initial_dir, AVStr default_ext) {
  return winABS._file_dialog(owner, title, filter, initial_dir, default_ext, true)
}

@marked
@flee
func AVBool winABS.set_text(anys VTime control, AVStr text) {
  if user32::IsWindow(control) != true {
    return false
  }
  VTime wide_text = winABS.wide_ptr(text)
  if wide_text == NONE {
    return false
  }
  return user32::SetWindowTextW(control, wide_text)
}

# Decode UTF-16LE read from a native wide-character buffer. Unpaired
# surrogates become U+FFFD so malformed external text cannot create invalid
# APL strings.
func anys Str winABS._decode_utf16(anys Bytes encoded, AVInt units) {
  VTime characters = []
  AVInt index = 0
  while (index < units) (-1) {
    AVInt offset = index * 2
    VTime first = std::int(encoded[offset]) + (std::int(encoded[offset + 1]) * 256)
    VTime scalar = first

    if (first >= 55296) and (first <= 56319) {
      if index + 1 < units {
        VTime next_offset = offset + 2
        VTime second = std::int(encoded[next_offset]) + (std::int(encoded[next_offset + 1]) * 256)
        if (second >= 56320) and (second <= 57343) {
          scalar = 65536 + ((first - 55296) * 1024) + (second - 56320)
          index += 1
        } else {
          scalar = 65533
        }
      } else {
        scalar = 65533
      }
    } else if (first >= 56320) and (first <= 57343) {
      scalar = 65533
    }

    std::add(characters, std::char(scalar))
    index += 1
  }
  return std::join(characters, "")
}

# Read a window or child-control caption without using the retired host-backed
# windows::window_text registry. The returned string is detached from the
# temporary UTF-16 buffer and inherits the capability's secrecy.
@marked
@flee
func anys Str winABS._read_text(anys VTime control) {
  if user32::IsWindow(control) != true {
    return NONE
  }

  VTime length = user32::GetWindowTextLengthW(control)
  if length < 0 {
    return NONE
  }
  VTime buffer = memory::malloc((length + 1) * 2)
  if buffer == NONE {
    return NONE
  }

  VTime copied = user32::GetWindowTextW(control, buffer, length + 1)
  if (copied < 0) or (copied > length) {
    return NONE
  }
  VTime encoded = memory::read(buffer, 0, copied * 2)
  if encoded == NONE {
    return NONE
  }
  return winABS._decode_utf16(encoded, copied)
}

# Read all RichEdit text with the control's own length query instead of the
# generic GetWindowText path. Both structures use the Win32 x64 layout.
@marked
@flee
func anys Str winABS.rich_edit_get_text(anys VTime control) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  if user32::SendMessageW(control, windows.EM_GETPASSWORDCHAR, 0, 0) != 0 {
    return ""
  }

  VTime length_info = memory::malloc(8)
  VTime text_info = memory::malloc(32)
  if (length_info == NONE) or (text_info == NONE) {
    return NONE
  }

  VTime length_address = memory::where(length_info, 0)
  VTime text_address = memory::where(text_info, 0)
  if (((length_address == NONE) or (length_address == 0)) or ((text_address == NONE) or (text_address == 0))) {
    return NONE
  }

  if memory::write_le(length_info, 0, windows.GTL_USECRLF, 4) != true {
    return NONE
  }
  if memory::write_le(length_info, 4, windows.CP_UNICODE, 4) != true {
    return NONE
  }

  VTime length = user32::SendMessageW(control, windows.EM_GETTEXTLENGTHEX, length_address, 0)
  if (length < 0) or (length > 2147483646) {
    return NONE
  }

  VTime byte_count = (length + 1) * 2
  VTime buffer = memory::malloc(byte_count)
  if buffer == NONE {
    return NONE
  }
  VTime buffer_address = memory::where(buffer, 0)
  if (buffer_address == NONE) or (buffer_address == 0) {
    return NONE
  }

  if memory::write_le(text_info, 0, byte_count, 4) != true {
    return NONE
  }
  if memory::write_le(text_info, 4, windows.GT_USECRLF, 4) != true {
    return NONE
  }
  if memory::write_le(text_info, 8, windows.CP_UNICODE, 4) != true {
    return NONE
  }
  if memory::write_le(text_info, 16, 0, 8) != true {
    return NONE
  }
  if memory::write_le(text_info, 24, 0, 8) != true {
    return NONE
  }

  VTime copied = user32::SendMessageW(control, windows.EM_GETTEXTEX, text_address, buffer_address)
  if (copied < 0) or (copied > length) {
    return NONE
  }
  VTime encoded = memory::read(buffer, 0, copied * 2)
  if encoded == NONE {
    return NONE
  }
  return winABS._decode_utf16(encoded, copied)
}

# Read a half-open UTF-16 range without allocating a buffer for the whole
# document. Callers can walk large documents in bounded chunks. The limit also
# keeps a mistaken range from requesting an unbounded APL allocation.
@marked
@flee
func anys Str winABS.rich_edit_get_range_text(anys VTime control, AVInt first, AVInt finish) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  if user32::SendMessageW(control, windows.EM_GETPASSWORDCHAR, 0, 0) != 0 {
    return ""
  }
  if (((first < 0) or (finish < first)) or (finish > 2147483647)) or ((finish - first) > 1048576) {
    return NONE
  }

  VTime text_info = memory::malloc(16)
  VTime text_buffer = memory::malloc(((finish - first) + 1) * 2)
  if (text_info == NONE) or (text_buffer == NONE) {
    return NONE
  }
  VTime info_address = memory::where(text_info, 0)
  VTime buffer_address = memory::where(text_buffer, 0)
  if (((info_address == NONE) or (info_address == 0)) or ((buffer_address == NONE) or (buffer_address == 0))) {
    return NONE
  }

  if memory::write_le(text_info, 0, first, 4) != true {
    return NONE
  }
  if memory::write_le(text_info, 4, finish, 4) != true {
    return NONE
  }
  if memory::write_le(text_info, 8, buffer_address, 8) != true {
    return NONE
  }

  VTime copied = user32::SendMessageW(control, windows.EM_GETTEXTRANGE, 0, info_address)
  if (copied < 0) or (copied > (finish - first)) {
    return NONE
  }
  VTime encoded = memory::read(text_buffer, 0, copied * 2)
  if encoded == NONE {
    return NONE
  }
  return winABS._decode_utf16(encoded, copied)
}

# Public reads return an empty string for edit controls which mask text as a password.
func anys Str winABS.get_text(anys VTime control) {
  AVInt password_character = user32::SendMessageW(control, windows.EM_GETPASSWORDCHAR, 0, 0)
  if password_character != 0 {
    return ""
  }
  return winABS._read_text(control)
}

# Selection positions are native edit-control character offsets (UTF-16 code
# units). `last = -1` selects through the end; `first = -1` clears selection.
func AVBool winABS.edit_set_selection(anys VTime control, AVInt first, AVInt last) {
  if user32::IsWindow(control) != true {
    return false
  }
  if ((winABS._i32_is_valid(first) != true) or (winABS._i32_is_valid(last) != true)) or ((first < -1) or (last < -1)) {
    return false
  }
  user32::SendMessageW(control, windows.EM_SETSEL, first, last)
  return true
}

# Return the current selection as [first, last] in UTF-16 code units.
@marked
@flee
func anys VTime winABS.edit_get_selection(anys VTime control) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  VTime selection_buffer = memory::malloc(8)
  if selection_buffer == NONE {
    return NONE
  }
  VTime selection_address = memory::where(selection_buffer, 0)
  if (selection_address == NONE) or (selection_address == 0) {
    return NONE
  }

  user32::SendMessageW(control, windows.EM_GETSEL, selection_address, selection_address + 4)
  VTime encoded = memory::read(selection_buffer, 0, 8)
  if encoded == NONE {
    return NONE
  }
  AVInt first = winABS._read_i32(encoded, 0)
  AVInt last = winABS._read_i32(encoded, 4)
  if ((first < 0) or (last < first)) {
    return NONE
  }
  return [first, last]
}

# These queries use RichEdit/Edit messages; visible-line indices are zero-based.
func anys VTime winABS.edit_line_count(anys VTime control) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  AVInt count = user32::SendMessageW(control, windows.EM_GETLINECOUNT, 0, 0)
  if count < 1 {
    return NONE
  }
  return count
}

# RichEdit/Edit positions are UTF-16 code-unit offsets. These helpers expose
# the control's own line mapping so editor status bars do not rescan the text.
func anys VTime winABS.edit_line_from_char(anys VTime control, AVInt position) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  if winABS._i32_is_valid(position) != true {
    return NONE
  }
  if position < 0 {
    return NONE
  }
  AVInt line = user32::SendMessageW(control, windows.EM_LINEFROMCHAR, position, 0)
  if line < 0 {
    return NONE
  }
  return line
}

func anys VTime winABS.edit_line_index(anys VTime control, AVInt line) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  if winABS._i32_is_valid(line) != true {
    return NONE
  }
  if line < 0 {
    return NONE
  }
  AVInt position = user32::SendMessageW(control, windows.EM_LINEINDEX, line, 0)
  if position < 0 {
    return NONE
  }
  return position
}

func anys VTime winABS.edit_line_length(anys VTime control, AVInt position) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  if winABS._i32_is_valid(position) != true {
    return NONE
  }
  if position < 0 {
    return NONE
  }
  AVInt length = user32::SendMessageW(control, windows.EM_LINELENGTH, position, 0)
  if length < 0 {
    return NONE
  }
  return length
}

# Return [zero_based_line, zero_based_utf16_column] for a document position.
func anys VTime winABS.edit_position_from_char(anys VTime control, AVInt position) {
  VTime line = winABS.edit_line_from_char(control, position)
  if line == NONE {
    return NONE
  }
  VTime line_start = winABS.edit_line_index(control, line)
  if line_start == NONE {
    return NONE
  }
  if position < line_start {
    return NONE
  }
  return [line, position - line_start]
}

func anys VTime winABS.edit_caret_position(anys VTime control) {
  VTime selection = winABS.edit_get_selection(control)
  if selection == NONE {
    return NONE
  }
  return winABS.edit_position_from_char(control, std::int(std::get(selection, 1)))
}

func anys VTime winABS.edit_first_visible_line(anys VTime control) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  AVInt line = user32::SendMessageW(control, windows.EM_GETFIRSTVISIBLELINE, 0, 0)
  if line < 0 {
    return NONE
  }
  return line
}

func AVBool winABS.edit_scroll_lines(anys VTime control, AVInt lines) {
  if user32::IsWindow(control) != true {
    return false
  }
  if winABS._i32_is_valid(lines) != true {
    return false
  }
  return user32::SendMessageW(control, windows.EM_LINESCROLL, 0, lines) != 0
}

@marked
@flee
func AVBool winABS.edit_replace_selection(anys VTime control, AVStr text, AVBool can_undo) {
  if user32::IsWindow(control) != true {
    return false
  }
  VTime wide_text = winABS.wide_ptr(text)
  if wide_text == NONE {
    return false
  }
  VTime text_address = memory::where(wide_text, 0)
  if (text_address == NONE) or (text_address == 0) {
    return false
  }
  # EM_REPLACESEL expects an integer wParam even though the public winABS
  # contract intentionally exposes the option as AVBool.
  if can_undo == true {
    user32::SendMessageW(control, windows.EM_REPLACESEL, 1, text_address)
  } else {
    user32::SendMessageW(control, windows.EM_REPLACESEL, 0, text_address)
  }
  return true
}

func AVBool winABS._edit_command(anys VTime control, AVInt message) {
  if user32::IsWindow(control) != true {
    return false
  }
  user32::SendMessageW(control, message, 0, 0)
  return true
}

func AVBool winABS.edit_cut(anys VTime control) {
  return winABS._edit_command(control, windows.WM_CUT)
}

func AVBool winABS.edit_copy(anys VTime control) {
  return winABS._edit_command(control, windows.WM_COPY)
}

func AVBool winABS.edit_paste(anys VTime control) {
  return winABS._edit_command(control, windows.WM_PASTE)
}

func AVBool winABS.edit_clear(anys VTime control) {
  return winABS._edit_command(control, windows.WM_CLEAR)
}

func AVBool winABS.edit_undo(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  return user32::SendMessageW(control, windows.WM_UNDO, 0, 0) != 0
}

func AVBool winABS.edit_can_undo(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  return user32::SendMessageW(control, windows.EM_CANUNDO, 0, 0) != 0
}

func AVBool winABS.edit_can_redo(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  return user32::SendMessageW(control, windows.EM_CANREDO, 0, 0) != 0
}

func AVBool winABS.edit_redo(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  return user32::SendMessageW(control, windows.EM_REDO, 0, 0) != 0
}

func AVBool winABS.edit_clear_history(anys VTime control) {
  if user32::IsWindow(control) != true {
    return false
  }
  user32::SendMessageW(control, windows.EM_EMPTYUNDOBUFFER, 0, 0)
  return true
}

func AVBool winABS.edit_select_all(anys VTime control) {
  return winABS.edit_set_selection(control, 0, -1)
}

@marked
@flee
func AVBool winABS._rich_edit_apply_format(anys VTime control, AVInt first, AVInt last, AVInt mask, AVInt effects, AVInt color) {
  if user32::IsWindow(control) != true {
    return false
  }
  if ((((winABS._i32_is_valid(first) != true) or (winABS._i32_is_valid(last) != true)) or ((first < 0) or (last < first))) or ((mask < 0) or (effects < 0))) {
    return false
  }
  if (((mask == windows.CFM_COLOR) or (mask == windows.CFM_BACKCOLOR)) and (winABS._color_is_valid(color) != true)) {
    return false
  }

  VTime selection_buffer = memory::malloc(8)
  VTime format_buffer = memory::malloc(120)
  if (selection_buffer == NONE) or (format_buffer == NONE) {
    return false
  }
  VTime selection_address = memory::where(selection_buffer, 0)
  VTime format_address = memory::where(format_buffer, 0)
  if (((selection_address == NONE) or (selection_address == 0)) or ((format_address == NONE) or (format_address == 0))) {
    return false
  }

  user32::SendMessageW(control, windows.EM_GETSEL, selection_address, selection_address + 4)
  VTime saved_selection = memory::read(selection_buffer, 0, 8)
  if saved_selection == NONE {
    return false
  }
  AVInt saved_first = winABS._read_i32(saved_selection, 0)
  AVInt saved_last = winABS._read_i32(saved_selection, 4)
  if (((saved_first < 0) or (saved_last < 0)) or (saved_last < saved_first)) {
    return false
  }

  if memory::write_le(format_buffer, 0, 120, 4) != true {
    return false
  }
  if memory::write_le(format_buffer, 4, mask, 4) != true {
    return false
  }
  if memory::write_le(format_buffer, 8, effects, 4) != true {
    return false
  }
  AVInt color_offset = 20
  if mask == windows.CFM_BACKCOLOR {
    color_offset = 96
  }
  if memory::write_le(format_buffer, color_offset, color, 4) != true {
    return false
  }

  user32::SendMessageW(control, windows.EM_SETSEL, first, last)
  VTime applied = user32::SendMessageW(control, windows.EM_SETCHARFORMAT, windows.SCF_SELECTION, format_address)
  user32::SendMessageW(control, windows.EM_SETSEL, saved_first, saved_last)
  return applied != 0
}

func AVBool winABS.rich_edit_set_text_color(anys VTime control, AVInt first, AVInt last, AVInt color) {
  return winABS._rich_edit_apply_format(control, first, last, windows.CFM_COLOR, 0, color)
}

func AVBool winABS.rich_edit_set_background_color(anys VTime control, AVInt first, AVInt last, AVInt color) {
  return winABS._rich_edit_apply_format(control, first, last, windows.CFM_BACKCOLOR, 0, color)
}

func AVBool winABS.rich_edit_set_bold(anys VTime control, AVInt first, AVInt last, AVBool enabled) {
  AVInt effects = 0
  if enabled == true {
    effects = windows.CFE_BOLD
  }
  return winABS._rich_edit_apply_format(control, first, last, windows.CFM_BOLD, effects, 0)
}

func AVBool winABS.rich_edit_set_italic(anys VTime control, AVInt first, AVInt last, AVBool enabled) {
  AVInt effects = 0
  if enabled == true {
    effects = windows.CFE_ITALIC
  }
  return winABS._rich_edit_apply_format(control, first, last, windows.CFM_ITALIC, effects, 0)
}

func AVBool winABS.rich_edit_set_underline(anys VTime control, AVInt first, AVInt last, AVBool enabled) {
  AVInt effects = 0
  if enabled == true {
    effects = windows.CFE_UNDERLINE
  }
  return winABS._rich_edit_apply_format(control, first, last, windows.CFM_UNDERLINE, effects, 0)
}

# Set face and point size on a UTF-16 range without moving the user's selection.
@marked
@flee
func AVBool winABS.rich_edit_set_font(anys VTime control, AVInt first, AVInt last, AVStr face, AVInt points) {
  if user32::IsWindow(control) != true {
    return false
  }
  if (((winABS._i32_is_valid(first) != true) or (winABS._i32_is_valid(last) != true)) or ((first < 0) or ((last < -1) or ((last != -1) and (last < first))))) {
    return false
  }
  if (points <= 0) or (points > 107374182) {
    return false
  }

  VTime face_bytes = winABS.utf16_bytes(face)
  if face_bytes == NONE {
    return false
  }
  AVInt face_byte_count = std::len(face_bytes)
  if (face_byte_count < 4) or (face_byte_count > 64) {
    return false
  }
  if (face_byte_count % 2 != 0) {
    return false
  }

  VTime selection_buffer = memory::malloc(8)
  VTime format_buffer = memory::malloc(120)
  if (selection_buffer == NONE) or (format_buffer == NONE) {
    return false
  }
  VTime selection_address = memory::where(selection_buffer, 0)
  VTime format_address = memory::where(format_buffer, 0)
  if (((selection_address == NONE) or (selection_address == 0)) or ((format_address == NONE) or (format_address == 0))) {
    return false
  }

  user32::SendMessageW(control, windows.EM_GETSEL, selection_address, selection_address + 4)
  VTime saved_selection = memory::read(selection_buffer, 0, 8)
  if saved_selection == NONE {
    return false
  }
  AVInt saved_first = winABS._read_i32(saved_selection, 0)
  AVInt saved_last = winABS._read_i32(saved_selection, 4)
  if (((saved_first < 0) or (saved_last < 0)) or (saved_last < saved_first)) {
    return false
  }

  AVInt mask = windows.CFM_FACE + windows.CFM_SIZE
  if memory::write_le(format_buffer, 0, 120, 4) != true {
    return false
  }
  if memory::write_le(format_buffer, 4, mask, 4) != true {
    return false
  }
  if memory::write_le(format_buffer, 8, 0, 4) != true {
    return false
  }
  if memory::write_le(format_buffer, 12, points * 20, 4) != true {
    return false
  }
  if memory::write(format_buffer, 26, face_bytes) != true {
    return false
  }

  user32::SendMessageW(control, windows.EM_SETSEL, first, last)
  VTime applied = user32::SendMessageW(control, windows.EM_SETCHARFORMAT, windows.SCF_SELECTION, format_address)
  user32::SendMessageW(control, windows.EM_SETSEL, saved_first, saved_last)
  return applied != 0
}

func anys VTime winABS.rich_edit_get_event_mask(anys VTime control) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  return user32::SendMessageW(control, windows.EM_GETEVENTMASK, 0, 0)
}

# Returns the previous RichEdit event mask, as EM_SETEVENTMASK does.
func anys VTime winABS.rich_edit_set_event_mask(anys VTime control, AVInt mask) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  if (mask < 0) or (mask > 4294967295) {
    return NONE
  }
  return user32::SendMessageW(control, windows.EM_SETEVENTMASK, 0, mask)
}

# Decode the copied WM_NOTIFY/EN_SELCHANGE event. Return
# [control_hwnd, control_id, selection_start, selection_end, selection_type].
func anys VTime winABS.rich_edit_selection_change(anys VTime event) {
  if std::len(event) != 10 {
    return NONE
  }
  if std::int(std::get(event, 1)) != windows.WM_NOTIFY {
    return NONE
  }
  if std::int(std::get(event, 6)) != windows.EN_SELCHANGE {
    return NONE
  }
  return [
    std::int(std::get(event, 4)),
    std::int(std::get(event, 5)),
    std::int(std::get(event, 7)),
    std::int(std::get(event, 8)),
    std::int(std::get(event, 9))
  ]
}

# Search forward in a UTF-16 range; finish = -1 searches through the end.
@marked
@flee
func anys VTime winABS.rich_edit_find_text(anys VTime control, anys Str text, AVInt start, AVInt finish, AVBool match_case, AVBool whole_word) {
  if user32::IsWindow(control) != true {
    return NONE
  }
  if (text == "") or (winABS._i32_is_valid(start) != true) {
    return NONE
  }
  if start < 0 {
    return NONE
  }
  if winABS._i32_is_valid(finish) != true {
    return NONE
  }
  if (finish < -1) or ((finish != -1) and (finish < start)) {
    return NONE
  }

  VTime wide_text = winABS.wide_ptr(text)
  VTime find_buffer = memory::malloc(24)
  if (wide_text == NONE) or (find_buffer == NONE) {
    return NONE
  }
  VTime text_address = memory::where(wide_text, 0)
  VTime find_address = memory::where(find_buffer, 0)
  if (((text_address == NONE) or (text_address == 0)) or ((find_address == NONE) or (find_address == 0))) {
    return NONE
  }

  if memory::write_le(find_buffer, 0, start, 4) != true {
    return NONE
  }
  if memory::write_le(find_buffer, 4, finish, 4) != true {
    return NONE
  }
  if memory::write_le(find_buffer, 8, text_address, 8) != true {
    return NONE
  }
  if memory::write_le(find_buffer, 16, -1, 4) != true {
    return NONE
  }
  if memory::write_le(find_buffer, 20, -1, 4) != true {
    return NONE
  }

  AVInt flags = windows.FR_DOWN
  if match_case == true {
    flags += windows.FR_MATCHCASE
  }
  if whole_word == true {
    flags += windows.FR_WHOLEWORD
  }
  VTime found = user32::SendMessageW(control, windows.EM_FINDTEXTEXW, flags, find_address)
  if found < 0 {
    return NONE
  }
  VTime encoded_end = memory::read(find_buffer, 20, 4)
  if encoded_end == NONE {
    return NONE
  }
  AVInt found_end = winABS._read_i32(encoded_end, 0)
  if found_end < found {
    return NONE
  }
  return [found, found_end]
}

# Replace non-overlapping forward matches through the end of a RichEdit
# document. Return [complete, replacement_count]; a native/allocation failure
# after earlier replacements preserves the count already completed.
@marked
@flee
func anys VTime winABS.rich_edit_replace_all(anys VTime control, AVStr search_text, AVStr replacement, AVBool match_case, AVBool whole_word) {
  if user32::IsWindow(control) != true {
    return [false, 0]
  }
  if search_text == "" {
    return [false, 0]
  }

  VTime encoded_replacement = winABS.utf16_bytes(replacement)
  if encoded_replacement == NONE {
    return [false, 0]
  }
  AVInt replacement_units = (std::len(encoded_replacement) / 2) - 1
  AVInt next_start = 0
  AVInt replacement_count = 0

  while (true) (-1) {
    VTime found_range = winABS.rich_edit_find_text(control, search_text, next_start, -1, match_case, whole_word)
    if found_range == NONE {
      return [true, replacement_count]
    }

    AVInt first = std::int(std::get(found_range, 0))
    AVInt finish = std::int(std::get(found_range, 1))
    if finish <= first {
      return [false, replacement_count]
    }
    if winABS.edit_set_selection(control, first, finish) != true {
      return [false, replacement_count]
    }
    if winABS.edit_replace_selection(control, replacement, true) != true {
      return [false, replacement_count]
    }

    replacement_count += 1
    next_start = first + replacement_units
  }
}

# Return the drawable client-area size as [width, height]. RECT stays private
# to this Win32 boundary and its temporary native buffer is scoped to the call.
@marked
@flee
func anys VTime winABS.client_size(anys VTime window) {
  VTime rectangle = memory::malloc(16)
  if rectangle == NONE {
    return NONE
  }
  if user32::GetClientRect(window, rectangle) != true {
    return NONE
  }
  VTime encoded = memory::read(rectangle, 0, 16)
  if encoded == NONE {
    return NONE
  }
  VTime width = std::int(encoded[8]) + (std::int(encoded[9]) * 256) + (std::int(encoded[10]) * 65536) + (std::int(encoded[11]) * 16777216)
  VTime height = std::int(encoded[12]) + (std::int(encoded[13]) * 256) + (std::int(encoded[14]) * 65536) + (std::int(encoded[15]) * 16777216)
  return [width, height]
}

func AVInt winABS._read_i32(anys Bytes encoded, AVInt offset) {
  VTime value = std::int(encoded[offset]) + (std::int(encoded[offset + 1]) * 256) + (std::int(encoded[offset + 2]) * 65536) + (std::int(encoded[offset + 3]) * 16777216)
  if value >= 2147483648 {
    value -= 4294967296
  }
  return value
}

func AVInt winABS._signed_i16(AVInt value) {
  if value >= 32768 {
    return value - 65536
  }
  return value
}

func anys VTime winABS.mouse_position(anys VTime event) {
  if std::len(event) != 4 {
    return NONE
  }
  AVInt message = std::int(std::get(event, 1))
  if ((((message != windows.WM_MOUSEMOVE) and (message != windows.WM_LBUTTONDOWN)) and (message != windows.WM_LBUTTONUP)) and (((message != windows.WM_MBUTTONDOWN) and (message != windows.WM_MBUTTONUP)) and (message != windows.WM_RBUTTONDOWN))) and (message != windows.WM_RBUTTONUP) {
    return NONE
  }
  AVInt packed = std::int(std::get(event, 3))
  if packed < 0 {
    packed += 4294967296
  }
  AVInt y = std::int(packed / 65536)
  AVInt x = packed - (y * 65536)
  return [winABS._signed_i16(x), winABS._signed_i16(y)]
}

func anys VTime winABS.mouse_button(anys VTime event) {
  if std::len(event) != 4 {
    return NONE
  }
  AVInt message = std::int(std::get(event, 1))
  if message == windows.WM_LBUTTONDOWN {
    return ["left", true]
  }
  if message == windows.WM_LBUTTONUP {
    return ["left", false]
  }
  if message == windows.WM_MBUTTONDOWN {
    return ["middle", true]
  }
  if message == windows.WM_MBUTTONUP {
    return ["middle", false]
  }
  if message == windows.WM_RBUTTONDOWN {
    return ["right", true]
  }
  if message == windows.WM_RBUTTONUP {
    return ["right", false]
  }
  return NONE
}

func anys VTime winABS.mouse_wheel_delta(anys VTime event) {
  if std::len(event) != 4 {
    return NONE
  }
  AVInt message = std::int(std::get(event, 1))
  if (message != windows.WM_MOUSEWHEEL) and (message != windows.WM_MOUSEHWHEEL) {
    return NONE
  }
  AVInt packed = std::int(std::get(event, 2))
  if packed < 0 {
    packed += 4294967296
  }
  AVInt high_word = std::int(packed / 65536)
  return winABS._signed_i16(high_word)
}

@marked
@flee
func anys VTime winABS.mouse_wheel_position(anys VTime window, anys VTime event) {
  if (window == 0) or (user32::IsWindow(window) != true) {
    return NONE
  }
  if std::len(event) != 4 {
    return NONE
  }
  AVInt message = std::int(std::get(event, 1))
  if (message != windows.WM_MOUSEWHEEL) and (message != windows.WM_MOUSEHWHEEL) {
    return NONE
  }

  AVInt packed = std::int(std::get(event, 3))
  if packed < 0 {
    packed += 4294967296
  }
  AVInt y = std::int(packed / 65536)
  AVInt x = packed - (y * 65536)
  x = winABS._signed_i16(x)
  y = winABS._signed_i16(y)

  VTime point = memory::malloc(8)
  if point == NONE {
    return NONE
  }
  if memory::write_le(point, 0, x, 4) != true {
    return NONE
  }
  if memory::write_le(point, 4, y, 4) != true {
    return NONE
  }
  VTime address = memory::where(point, 0)
  if (address == NONE) or (address == 0) {
    return NONE
  }
  if user32::ScreenToClient(window, address) != true {
    return NONE
  }
  AVBytes encoded = memory::read(point, 0, 8)
  if encoded == NONE {
    return NONE
  }
  return [winABS._read_i32(encoded, 0), winABS._read_i32(encoded, 4)]
}

func anys VTime winABS.key_code(anys VTime event) {
  if std::len(event) != 4 {
    return NONE
  }
  AVInt message = std::int(std::get(event, 1))
  if ((message != windows.WM_KEYDOWN) and (message != windows.WM_KEYUP)) and (message != windows.WM_CHAR) {
    return NONE
  }
  return std::int(std::get(event, 2))
}

@marked
@flee
func anys VTime winABS.window_bounds(anys VTime window) {
  VTime rectangle = memory::malloc(16)
  if rectangle == NONE {
    return NONE
  }
  if user32::GetWindowRect(window, rectangle) != true {
    return NONE
  }
  VTime encoded = memory::read(rectangle, 0, 16)
  if encoded == NONE {
    return NONE
  }
  AVInt left = winABS._read_i32(encoded, 0)
  AVInt top = winABS._read_i32(encoded, 4)
  AVInt right = winABS._read_i32(encoded, 8)
  AVInt bottom = winABS._read_i32(encoded, 12)
  return [left, top, right - left, bottom - top]
}

func AVBool winABS.set_bounds(anys VTime window, AVInt x, AVInt y, AVInt width, AVInt height) {
  if user32::IsWindow(window) != true {
    return false
  }
  if (width <= 0) or (height <= 0) {
    return false
  }
  if ((((winABS._i32_is_valid(x)) and (winABS._i32_is_valid(y))) != true) or (((winABS._i32_is_valid(width)) and (winABS._i32_is_valid(height))) != true)) {
    return false
  }
  return user32::SetWindowPos(window, 0, x, y, width, height, windows.SWP_NOZORDER + windows.SWP_NOACTIVATE)
}

# Schedule a WM_PAINT for the full client area without exposing a RECT pointer.
func AVBool winABS.invalidate(anys VTime window, AVBool erase_background) {
  if user32::IsWindow(window) != true {
    return false
  }
  return user32::InvalidateRect(window, 0, erase_background)
}

# Window-owned timer with a null TIMERPROC: expiry arrives as WM_TIMER in the
# ordinary callback queue. Reusing an ID resets that window's existing timer.
func AVBool winABS.set_timer(anys VTime window, AVInt identifier, AVInt milliseconds) {
  if ((identifier <= 0) or (milliseconds <= 0)) or (milliseconds > 2147483647) {
    return false
  }
  if user32::IsWindow(window) != true {
    return false
  }
  return user32::SetTimer(window, identifier, milliseconds, 0) != 0
}

func AVBool winABS.kill_timer(anys VTime window, AVInt identifier) {
  if identifier <= 0 {
    return false
  }
  if user32::IsWindow(window) != true {
    return false
  }
  return user32::KillTimer(window, identifier)
}

func AVBool winABS.is_timer_event(anys VTime event, anys VTime window, AVInt identifier) {
  if std::len(event) != 4 {
    return false
  }
  VTime address = memory::where(window, 0)
  if address == NONE {
    return false
  }
  return ((std::get(event, 0) == address) and (std::int(std::get(event, 1)) == windows.WM_TIMER)) and (std::int(std::get(event, 2)) == identifier)
}

# Run the ordinary User32 queue until this bootstrap surface is closed.  The
# 64-bit MSG record remains an implementation detail: callers receive only a
# normal exit status.  A top-level STATIC window lets DefWindowProcW process
# WM_CLOSE, so after DispatchMessageW the IsWindow check observes destruction.
# Once that happens this wrapper also retires the now-invalid APL handle.
@marked
@flee
func AVInt winABS.wait_until_closed(anys VTime window) {
  if window == 0 {
    return -1
  }

  VTime message = memory::malloc(48)
  if message == NONE {
    return -1
  }

  while (true) (-1) {
    if user32::IsWindow(window) != true {
      if winABS._retire(window) != true {
        return -1
      }
      return 0
    }

    VTime received = user32::GetMessageW(message, 0, 0, 0)
    if received == -1 {
      return -1
    }
    if received == 0 {
      return 0
    }
    # TranslateMessage returning false only means this message had no character
    # translation; it is still a valid message and must be dispatched.
    user32::TranslateMessage(message)
    user32::DispatchMessageW(message)
  }
}

# Block for Win32 messages and return queued callback events one at a time as
# [1, [hwnd, message, wparam, lparam]]. On WM_QUIT return [0, NONE]; on a
# GetMessageW failure return [-1, NONE]. The callback itself must be a
# WNDPROC_DEFAULT endpoint so DefWindowProcW handles each message first.
@marked
@flee
func anys VTime winABS.wait_callback(anys VTime callback) {
  VTime message = memory::malloc(48)
  if message == NONE {
    return [-1, NONE]
  }

  while (true) (-1) {
    VTime queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }

    VTime received = user32::GetMessageW(message, 0, 0, 0)
    if received == -1 {
      return [-1, NONE]
    }
    if received == 0 {
      return [0, NONE]
    }

    user32::TranslateMessage(message)
    user32::DispatchMessageW(message)

    queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }
  }
}

# Like wait_callback, but translate configured keyboard accelerators before
# dispatching each message. A translated key sends WM_COMMAND synchronously;
# ordinary messages still follow TranslateMessage/DispatchMessageW.
@marked
@flee
func anys VTime winABS.wait_callback_accelerated(anys VTime callback, anys VTime window, anys VTime accelerator_table) {
  if ((user32::IsWindow(window) != true) or (callback == 0)) or (accelerator_table == 0) {
    return [-1, NONE]
  }
  VTime message = memory::malloc(48)
  if message == NONE {
    return [-1, NONE]
  }

  while (true) (-1) {
    VTime queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }
    VTime received = user32::GetMessageW(message, 0, 0, 0)
    if received == -1 {
      return [-1, NONE]
    }
    if received == 0 {
      return [0, NONE]
    }

    VTime translated = user32::TranslateAcceleratorW(window, accelerator_table, message)
    if translated == 0 {
      user32::TranslateMessage(message)
      user32::DispatchMessageW(message)
    }

    queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }
  }
}

# Wait for one callback without starving work such as child-process polling.
# Return [1, arguments] for a callback, [2, NONE] on timeout, [0, NONE] on
# WM_QUIT, or [-1, error_code] for a Win32 wait failure.
@marked
@flee
func anys VTime winABS.wait_callback_timeout(anys VTime callback, AVInt milliseconds) {
  if (callback == 0) or ((milliseconds < 0) or (milliseconds >= 4294967295)) {
    return [-1, 87]
  }
  VTime message = memory::malloc(48)
  if message == NONE {
    return [-1, 8]
  }
  VTime started = kernel32::GetTickCount64()
  AVBool attempted = false
  while (true) (-1) {
    VTime queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }
    VTime elapsed = kernel32::GetTickCount64() - started
    if (attempted == true) and (elapsed >= milliseconds) {
      return [2, NONE]
    }
    attempted = true
    if user32::PeekMessageW(message, 0, 0, 0, 1) {
      VTime encoded = memory::read(message, 8, 4)
      if encoded == NONE {
        return [-1, 13]
      }
      VTime message_id = std::int(encoded[0]) + (std::int(encoded[1]) * 256) + (std::int(encoded[2]) * 65536) + (std::int(encoded[3]) * 16777216)
      if message_id == windows.WM_QUIT {
        return [0, NONE]
      }
      user32::TranslateMessage(message)
      user32::DispatchMessageW(message)
      queued = windows::next_callback(callback)
      if queued != NONE {
        return [1, queued]
      }
      continue
    }
    # PeekMessage dispatches sent messages even when it returns false.
    queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }
    VTime remaining = milliseconds - (kernel32::GetTickCount64() - started)
    if remaining <= 0 {
      return [2, NONE]
    }
    VTime status = user32::MsgWaitForMultipleObjectsEx(0, 0, remaining, windows.QS_ALLINPUT, windows.MWMO_INPUTAVAILABLE)
    if status == windows.WAIT_TIMEOUT {
      return [2, NONE]
    }
    if status == windows.WAIT_FAILED {
      return [-1, kernel32::GetLastError()]
    }
    if status != windows.WAIT_OBJECT_0 {
      return [-1, status]
    }
  }
}

func AVInt winABS.sleep(AVInt milliseconds) {
  kernel32::Sleep(milliseconds)
  return 0
}

# Finite message wait with accelerator translation. Same statuses as
# wait_callback_timeout. At most one posted message is dispatched per deadline
# check, so a busy thread queue cannot hide the timeout indefinitely.
@marked
@flee
func anys VTime winABS.wait_callback_accelerated_timeout(anys VTime callback, anys VTime window, anys VTime accelerator_table, AVInt milliseconds) {
  if ((callback == 0) or (accelerator_table == 0)) or ((milliseconds < 0) or (milliseconds >= 4294967295)) {
    return [-1, 87]
  }
  if user32::IsWindow(window) != true {
    return [-1, 1400]
  }
  VTime message = memory::malloc(48)
  if message == NONE {
    return [-1, 8]
  }
  VTime started = kernel32::GetTickCount64()
  AVBool attempted = false
  while (true) (-1) {
    VTime queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }
    VTime elapsed = kernel32::GetTickCount64() - started
    if (attempted == true) and (elapsed >= milliseconds) {
      return [2, NONE]
    }
    attempted = true
    if user32::PeekMessageW(message, 0, 0, 0, 1) {
      VTime encoded = memory::read(message, 8, 4)
      if encoded == NONE {
        return [-1, 13]
      }
      VTime message_id = std::int(encoded[0]) + (std::int(encoded[1]) * 256) + (std::int(encoded[2]) * 65536) + (std::int(encoded[3]) * 16777216)
      if message_id == windows.WM_QUIT {
        return [0, NONE]
      }
      if user32::TranslateAcceleratorW(window, accelerator_table, message) == 0 {
        user32::TranslateMessage(message)
        user32::DispatchMessageW(message)
      }
      continue
    }
    # PeekMessage also dispatches sent messages even when it returns false.
    queued = windows::next_callback(callback)
    if queued != NONE {
      return [1, queued]
    }
    VTime remaining = milliseconds - (kernel32::GetTickCount64() - started)
    if remaining <= 0 {
      return [2, NONE]
    }
    VTime status = user32::MsgWaitForMultipleObjectsEx(0, 0, remaining, windows.QS_ALLINPUT, windows.MWMO_INPUTAVAILABLE)
    if status == windows.WAIT_TIMEOUT {
      return [2, NONE]
    }
    if status == windows.WAIT_FAILED {
      return [-1, kernel32::GetLastError()]
    }
    if status != windows.WAIT_OBJECT_0 {
      return [-1, status]
    }
  }
}

# Draw one UTF-16 string over a solid backbuffer and present it in one BitBlt.
# The text buffer, device contexts, bitmap, and brush remain scoped to this call.
@marked
@flee
func AVBool winABS.paint_backbuffer_text(anys VTime window, AVInt width, AVInt height, AVInt background, AVInt x, AVInt y, AVStr text, AVInt color) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (((winABS._color_is_valid(background) != true) or (winABS._color_is_valid(color) != true)) or ((winABS._i32_is_valid(x) != true) or (winABS._i32_is_valid(y) != true))) {
    return false
  }

  VTime encoded = winABS.utf16_bytes(text)
  if encoded == NONE {
    return false
  }
  AVInt character_count = (std::len(encoded) / 2) - 1
  if ((character_count < 0) or (character_count > 2147483647)) {
    return false
  }
  VTime wide_text = winABS.wide_ptr(text)
  if wide_text == NONE {
    return false
  }

  VTime screen = user32::GetDC(window)
  VTime buffer = 0
  VTime bitmap = 0
  VTime background_brush = 0
  VTime previous_bitmap = 0
  VTime previous_brush = 0

  if screen == 0 {
    return false
  }
  buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  if previous_bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  previous_brush = gdi32::SelectObject(buffer, background_brush)
  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  AVBool background_restored = winABS._restore_object(buffer, previous_brush)
  previous_brush = 0
  AVBool background_deleted = winABS._delete_object(background_brush)
  background_brush = 0
  if ((filled != true) or ((background_restored != true) or (background_deleted != true))) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  VTime background_mode = gdi32::SetBkMode(buffer, windows.TRANSPARENT)
  VTime text_color = gdi32::SetTextColor(buffer, color)
  if (background_mode == 0) or (text_color == 4294967295) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  AVBool drawn = gdi32::TextOutW(buffer, x, y, wide_text, character_count)
  AVBool copied = false
  if drawn == true {
    copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  }
  AVBool clean = winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
  return ((drawn and copied) and clean)
}

# Present one solid COLORREF through a compatible memory DC. This is the
# cheap base primitive: unlike a SetPixel loop it uses a fixed number of
# foreign calls regardless of surface size.
func AVBool winABS.paint_backbuffer_color(anys VTime window, AVInt width, AVInt height, AVInt color) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (winABS._color_is_valid(color) != true) {
    return false
  }

  VTime screen = user32::GetDC(window)
  VTime buffer = 0
  VTime bitmap = 0
  VTime brush = 0
  VTime previous_bitmap = 0
  VTime previous_brush = 0

  if screen != 0 {
    buffer = gdi32::CreateCompatibleDC(screen)
  }
  if buffer != 0 {
    bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  }
  if bitmap != 0 {
    brush = gdi32::CreateSolidBrush(color)
  }
  if brush != 0 {
    previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  }
  if previous_bitmap != 0 {
    previous_brush = gdi32::SelectObject(buffer, brush)
  }

  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, brush, previous_brush)
    return false
  }

  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  AVBool clean = winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, brush, previous_brush)
  return ((filled and copied) and clean)
}

# Draw records [x1, y1, x2, y2, COLORREF, pen_width] into one backbuffer and
# present the finished frame in a single BitBlt.
func AVBool winABS.paint_backbuffer_lines(anys VTime window, AVInt width, AVInt height, AVInt background, List lines) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (winABS._color_is_valid(background) != true) {
    return false
  }

  VTime screen = user32::GetDC(window)
  VTime buffer = 0
  VTime bitmap = 0
  VTime background_brush = 0
  VTime previous_bitmap = 0
  VTime previous_brush = 0

  if screen == 0 {
    return false
  }
  buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  if previous_bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  previous_brush = gdi32::SelectObject(buffer, background_brush)
  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  AVBool background_restored = winABS._restore_object(buffer, previous_brush)
  previous_brush = 0
  AVBool background_deleted = winABS._delete_object(background_brush)
  background_brush = 0
  if ((filled != true) or ((background_restored != true) or (background_deleted != true))) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  pick(lines): line {
    if winABS._line_is_valid(line) != true {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime x1 = std::int(std::get(line, 0))
    VTime y1 = std::int(std::get(line, 1))
    VTime x2 = std::int(std::get(line, 2))
    VTime y2 = std::int(std::get(line, 3))
    VTime color = std::int(std::get(line, 4))
    VTime pen_width = std::int(std::get(line, 5))
    VTime pen = gdi32::CreatePen(windows.PS_SOLID, pen_width, color)
    if pen == 0 {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime previous_pen = gdi32::SelectObject(buffer, pen)
    if previous_pen == 0 {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, pen, 0)
      return false
    }
    AVBool moved = gdi32::MoveToEx(buffer, x1, y1, 0)
    AVBool drawn = false
    if moved == true {
      drawn = gdi32::LineTo(buffer, x2, y2)
    }
    AVBool pen_restored = winABS._restore_object(buffer, previous_pen)
    AVBool pen_deleted = winABS._delete_object(pen)
    if ((moved != true) or (drawn != true)) or ((pen_restored != true) or (pen_deleted != true)) {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
  }

  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  AVBool clean = winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
  return (copied and clean)
}

# Present filled axis-aligned rectangles in one compatible memory DC.
# Each rectangle is [x, y, width, height, COLORREF]. Invalid descriptions
# fail without transferring a malformed value into GDI.
func AVBool winABS.paint_backbuffer_rectangles(anys VTime window, AVInt width, AVInt height, AVInt background, List rectangles) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (winABS._color_is_valid(background) != true) {
    return false
  }

  VTime screen = user32::GetDC(window)
  VTime buffer = 0
  VTime bitmap = 0
  VTime background_brush = 0
  VTime previous_bitmap = 0
  VTime previous_brush = 0

  if screen == 0 {
    return false
  }
  buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  if previous_bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  previous_brush = gdi32::SelectObject(buffer, background_brush)
  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  AVBool background_restored = winABS._restore_object(buffer, previous_brush)
  previous_brush = 0
  AVBool background_deleted = winABS._delete_object(background_brush)
  background_brush = 0
  if ((filled != true) or (background_restored != true)) or (background_deleted != true) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  pick(rectangles): rectangle {
    if winABS._rectangle_is_valid(rectangle) != true {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime x = std::int(std::get(rectangle, 0))
    VTime y = std::int(std::get(rectangle, 1))
    VTime rectangle_width = std::int(std::get(rectangle, 2))
    VTime rectangle_height = std::int(std::get(rectangle, 3))
    VTime color = std::int(std::get(rectangle, 4))
    VTime brush = gdi32::CreateSolidBrush(color)
    if brush == 0 {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    previous_brush = gdi32::SelectObject(buffer, brush)
    if previous_brush == 0 {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, brush, previous_brush)
      return false
    }
    VTime drawn = gdi32::PatBlt(buffer, x, y, rectangle_width, rectangle_height, windows.PATCOPY)
    AVBool brush_restored = winABS._restore_object(buffer, previous_brush)
    previous_brush = 0
    AVBool brush_deleted = winABS._delete_object(brush)
    brush = 0
    if ((drawn != true) or (brush_restored != true)) or (brush_deleted != true) {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, brush, previous_brush)
      return false
    }
  }

  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  AVBool clean = winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
  return (copied and clean)
}

# Draw [left, top, right, bottom, fill_COLORREF, outline_COLORREF, pen_width]
# records into one backbuffer and present the completed frame once.
func AVBool winABS.paint_backbuffer_ellipses(anys VTime window, AVInt width, AVInt height, AVInt background, List ellipses) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (winABS._color_is_valid(background) != true) {
    return false
  }

  VTime screen = user32::GetDC(window)
  VTime buffer = 0
  VTime bitmap = 0
  VTime background_brush = 0
  VTime previous_bitmap = 0
  VTime previous_brush = 0

  if screen == 0 {
    return false
  }
  buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  if previous_bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  previous_brush = gdi32::SelectObject(buffer, background_brush)
  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  AVBool background_restored = winABS._restore_object(buffer, previous_brush)
  previous_brush = 0
  AVBool background_deleted = winABS._delete_object(background_brush)
  background_brush = 0
  if ((filled != true) or ((background_restored != true) or (background_deleted != true))) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  pick(ellipses): ellipse {
    if winABS._ellipse_is_valid(ellipse) != true {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime left = std::int(std::get(ellipse, 0))
    VTime top = std::int(std::get(ellipse, 1))
    VTime right = std::int(std::get(ellipse, 2))
    VTime bottom = std::int(std::get(ellipse, 3))
    VTime fill = std::int(std::get(ellipse, 4))
    VTime outline = std::int(std::get(ellipse, 5))
    VTime pen_width = std::int(std::get(ellipse, 6))
    VTime brush = gdi32::CreateSolidBrush(fill)
    if brush == 0 {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime pen = gdi32::CreatePen(windows.PS_SOLID, pen_width, outline)
    if pen == 0 {
      winABS._delete_object(brush)
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime old_brush = gdi32::SelectObject(buffer, brush)
    if old_brush == 0 {
      winABS._delete_object(pen)
      winABS._delete_object(brush)
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime old_pen = gdi32::SelectObject(buffer, pen)
    if old_pen == 0 {
      winABS._restore_object(buffer, old_brush)
      winABS._delete_object(pen)
      winABS._delete_object(brush)
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    AVBool drawn = gdi32::Ellipse(buffer, left, top, right, bottom)
    AVBool pen_restored = winABS._restore_object(buffer, old_pen)
    AVBool brush_restored = winABS._restore_object(buffer, old_brush)
    AVBool pen_deleted = winABS._delete_object(pen)
    AVBool brush_deleted = winABS._delete_object(brush)
    if (((drawn != true) or ((pen_restored != true) or (brush_restored != true))) or ((pen_deleted != true) or (brush_deleted != true))) {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
  }

  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  AVBool clean = winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
  return (copied and clean)
}

# Draw [fill_COLORREF, outline_COLORREF, pen_width, [[x, y], ...]] records.
# The private POINT buffer is reused and scoped to this call.
@marked
@flee
func AVBool winABS.paint_backbuffer_polygons(anys VTime window, AVInt width, AVInt height, AVInt background, List polygons) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (winABS._color_is_valid(background) != true) {
    return false
  }
  if std::len(polygons) > 256 {
    return false
  }
  pick(polygons): polygon {
    if winABS._polygon_is_valid(polygon) != true {
      return false
    }
  }

  VTime point_buffer = memory::malloc(32768)
  if point_buffer == NONE {
    return false
  }

  VTime screen = user32::GetDC(window)
  VTime buffer = 0
  VTime bitmap = 0
  VTime background_brush = 0
  VTime previous_bitmap = 0
  VTime previous_brush = 0

  if screen == 0 {
    return false
  }
  buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  if previous_bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  previous_brush = gdi32::SelectObject(buffer, background_brush)
  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  AVBool background_restored = winABS._restore_object(buffer, previous_brush)
  previous_brush = 0
  AVBool background_deleted = winABS._delete_object(background_brush)
  background_brush = 0
  if ((filled != true) or ((background_restored != true) or (background_deleted != true))) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  pick(polygons): polygon {
    VTime fill = std::int(std::get(polygon, 0))
    VTime outline = std::int(std::get(polygon, 1))
    VTime pen_width = std::int(std::get(polygon, 2))
    VTime points = std::get(polygon, 3)
    VTime point_count = std::len(points)
    VTime point_index = 0
    while (point_index < point_count) (-1) {
      VTime point = std::get(points, point_index)
      VTime x = std::int(std::get(point, 0))
      VTime y = std::int(std::get(point, 1))
      VTime point_offset = point_index * 8
      if memory::write_le(point_buffer, point_offset, x, 4) != true {
        winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
        return false
      }
      if memory::write_le(point_buffer, point_offset + 4, y, 4) != true {
        winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
        return false
      }
      point_index += 1
    }

    VTime brush = gdi32::CreateSolidBrush(fill)
    if brush == 0 {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime pen = gdi32::CreatePen(windows.PS_SOLID, pen_width, outline)
    if pen == 0 {
      winABS._delete_object(brush)
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime old_brush = gdi32::SelectObject(buffer, brush)
    if old_brush == 0 {
      winABS._delete_object(pen)
      winABS._delete_object(brush)
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    VTime old_pen = gdi32::SelectObject(buffer, pen)
    if old_pen == 0 {
      winABS._restore_object(buffer, old_brush)
      winABS._delete_object(pen)
      winABS._delete_object(brush)
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
    AVBool drawn = gdi32::Polygon(buffer, point_buffer, point_count)
    AVBool pen_restored = winABS._restore_object(buffer, old_pen)
    AVBool brush_restored = winABS._restore_object(buffer, old_brush)
    AVBool pen_deleted = winABS._delete_object(pen)
    AVBool brush_deleted = winABS._delete_object(brush)
    if (((drawn != true) or ((pen_restored != true) or (brush_restored != true))) or ((pen_deleted != true) or (brush_deleted != true))) {
      winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
      return false
    }
  }

  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  AVBool clean = winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, 0, 0)
  return (copied and clean)
}

# Render a small visible cross over a caller-chosen background through a
# compatible memory DC and present it in one BitBlt. The temporary GDI
# objects never leave this function.
func AVBool winABS.paint_backbuffer_cross(anys VTime window, AVInt width, AVInt height, AVInt background, AVInt color) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or ((winABS._color_is_valid(background) != true) or (winABS._color_is_valid(color) != true)) {
    return false
  }

  VTime screen = user32::GetDC(window)
  VTime buffer = 0
  VTime bitmap = 0
  VTime background_brush = 0
  VTime cross_brush = 0
  VTime previous_bitmap = 0
  VTime previous_brush = 0

  if screen == 0 {
    return false
  }
  buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  cross_brush = gdi32::CreateSolidBrush(color)
  if cross_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }

  previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  if previous_bitmap == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  previous_brush = gdi32::SelectObject(buffer, background_brush)
  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, background_brush, previous_brush)
    return false
  }
  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  AVBool background_restored = winABS._restore_object(buffer, previous_brush)
  previous_brush = 0
  AVBool background_deleted = winABS._delete_object(background_brush)
  background_brush = 0
  if ((filled != true) or (background_restored != true)) or (background_deleted != true) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, cross_brush, previous_brush)
    return false
  }

  VTime center_x = width / 2
  VTime center_y = height / 2
  previous_brush = gdi32::SelectObject(buffer, cross_brush)
  if previous_brush == 0 {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, cross_brush, previous_brush)
    return false
  }
  VTime horizontal = gdi32::PatBlt(buffer, center_x - 20, center_y, 41, 1, windows.PATCOPY)
  VTime vertical = gdi32::PatBlt(buffer, center_x, center_y - 20, 1, 41, windows.PATCOPY)
  AVBool cross_restored = winABS._restore_object(buffer, previous_brush)
  previous_brush = 0
  AVBool cross_deleted = winABS._delete_object(cross_brush)
  cross_brush = 0
  if ((((filled and horizontal) and vertical) != true) or (cross_restored != true)) or (cross_deleted != true) {
    winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, cross_brush, previous_brush)
    return false
  }

  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  AVBool clean = winABS._dispose_backbuffer(window, screen, buffer, bitmap, previous_bitmap, cross_brush, previous_brush)
  return (copied and clean)
}
