# High-level Windows conveniences built on explicit `windows` DLL imports.
# `windows` keeps ABI truth visible; winABS owns temporary UTF-16 buffers.

include >> windows
include >> raw_memory

AVInt winABS.MB_OK = 0
AVInt winABS.MB_OKCANCEL = 1
AVInt winABS.MB_YESNO = 4
AVInt winABS.MB_ICONERROR = 16
AVInt winABS.MB_ICONWARNING = 48
AVInt winABS.MB_ICONINFORMATION = 64

func AVBool winABS.available() {
  return std::windows_available()
}

func AVInt winABS.last_error() {
  return kernel32::GetLastError()
}

func AVInt winABS.current_process_id() {
  return kernel32::GetCurrentProcessId()
}

func anys VTime winABS.wide_ptr(AVStr text) {
  AVBytes encoded = std::windows_utf16(text)
  VTime pointer = memory::malloc(std::len(encoded))
  memory::write(pointer, 0, encoded)
  return pointer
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
  return (color >= 0) and (color <= 4294967295)
}

func AVBool winABS._i32_is_valid(AVInt value) {
  return (value >= -2147483648) and (value <= 2147483647)
}

func AVBool winABS._surface_dimensions_are_valid(AVInt width, AVInt height) {
  if (width <= 0) or (height <= 0) {
    return false
  }
  return (winABS._i32_is_valid(width)) and (winABS._i32_is_valid(height))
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
  if ((winABS._i32_is_valid(x) and winABS._i32_is_valid(y)) != true) or ((winABS._i32_is_valid(width) and winABS._i32_is_valid(height)) != true) {
    return false
  }
  return winABS._color_is_valid(color)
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
  return user32::CreateWindowExW(0, class_name, caption, windows.WS_OVERLAPPEDWINDOW, windows.CW_USEDEFAULT, windows.CW_USEDEFAULT, width, height, 0, 0, 0, 0)
}

@marked
@flee
func AVInt winABS.message_box(AVStr text, AVStr caption, AVInt kind) {
  VTime wide_text = winABS.wide_ptr(text)
  VTime wide_caption = winABS.wide_ptr(caption)
  return user32::MessageBoxW(0, wide_text, wide_caption, kind)
}

func AVBool winABS.show(anys VTime window) {
  VTime shown = user32::ShowWindow(window, windows.SW_SHOW)
  VTime updated = user32::UpdateWindow(window)
  return shown or updated
}

func AVBool winABS.destroy(anys VTime window) {
  if user32::DestroyWindow(window) != true {
    return false
  }
  return windows::retire(window)
}

func AVInt winABS.sleep(AVInt milliseconds) {
  kernel32::Sleep(milliseconds)
  return 0
}

# Present one solid COLORREF through a compatible memory DC. This is the
# cheap base primitive: unlike a SetPixel loop it uses a fixed number of
# foreign calls regardless of surface size.
func AVBool winABS.paint_backbuffer_color(anys VTime window, AVInt width, AVInt height, AVInt color) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (winABS._color_is_valid(color) != true) {
    return false
  }

  VTime screen = user32::GetDC(window)
  if screen == 0 {
    return false
  }
  VTime buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    user32::ReleaseDC(window, screen)
    return false
  }
  VTime bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }
  VTime brush = gdi32::CreateSolidBrush(color)
  if brush == 0 {
    gdi32::DeleteObject(bitmap)
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }

  VTime previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  VTime previous_brush = gdi32::SelectObject(buffer, brush)
  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  gdi32::SelectObject(buffer, previous_brush)
  gdi32::SelectObject(buffer, previous_bitmap)
  gdi32::DeleteObject(brush)
  gdi32::DeleteObject(bitmap)
  gdi32::DeleteDC(buffer)
  user32::ReleaseDC(window, screen)
  return filled and copied
}

# Present filled axis-aligned rectangles in one compatible memory DC.
# Each rectangle is [x, y, width, height, COLORREF]. Invalid descriptions
# fail without transferring a malformed value into GDI.
func AVBool winABS.paint_backbuffer_rectangles(anys VTime window, AVInt width, AVInt height, AVInt background, List rectangles) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or (winABS._color_is_valid(background) != true) {
    return false
  }

  VTime screen = user32::GetDC(window)
  if screen == 0 {
    return false
  }
  VTime buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    user32::ReleaseDC(window, screen)
    return false
  }
  VTime bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }
  VTime background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    gdi32::DeleteObject(bitmap)
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }

  VTime previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  VTime previous_brush = gdi32::SelectObject(buffer, background_brush)
  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  gdi32::SelectObject(buffer, previous_brush)
  gdi32::DeleteObject(background_brush)
  if filled != true {
    gdi32::SelectObject(buffer, previous_bitmap)
    gdi32::DeleteObject(bitmap)
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }

  pick(rectangles): rectangle {
    if winABS._rectangle_is_valid(rectangle) != true {
      gdi32::SelectObject(buffer, previous_bitmap)
      gdi32::DeleteObject(bitmap)
      gdi32::DeleteDC(buffer)
      user32::ReleaseDC(window, screen)
      return false
    }
    VTime x = std::int(std::get(rectangle, 0))
    VTime y = std::int(std::get(rectangle, 1))
    VTime rectangle_width = std::int(std::get(rectangle, 2))
    VTime rectangle_height = std::int(std::get(rectangle, 3))
    VTime color = std::int(std::get(rectangle, 4))
    VTime brush = gdi32::CreateSolidBrush(color)
    if brush == 0 {
      gdi32::SelectObject(buffer, previous_bitmap)
      gdi32::DeleteObject(bitmap)
      gdi32::DeleteDC(buffer)
      user32::ReleaseDC(window, screen)
      return false
    }
    previous_brush = gdi32::SelectObject(buffer, brush)
    VTime drawn = gdi32::PatBlt(buffer, x, y, rectangle_width, rectangle_height, windows.PATCOPY)
    gdi32::SelectObject(buffer, previous_brush)
    gdi32::DeleteObject(brush)
    if drawn != true {
      gdi32::SelectObject(buffer, previous_bitmap)
      gdi32::DeleteObject(bitmap)
      gdi32::DeleteDC(buffer)
      user32::ReleaseDC(window, screen)
      return false
    }
  }

  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  gdi32::SelectObject(buffer, previous_bitmap)
  gdi32::DeleteObject(bitmap)
  gdi32::DeleteDC(buffer)
  user32::ReleaseDC(window, screen)
  return copied
}

# Render a small visible cross over a caller-chosen background through a
# compatible memory DC and present it in one BitBlt. The temporary GDI
# objects never leave this function.
func AVBool winABS.paint_backbuffer_cross(anys VTime window, AVInt width, AVInt height, AVInt background, AVInt color) {
  if ((window == 0) or (winABS._surface_dimensions_are_valid(width, height) != true)) or ((winABS._color_is_valid(background) != true) or (winABS._color_is_valid(color) != true)) {
    return false
  }

  VTime screen = user32::GetDC(window)
  if screen == 0 {
    return false
  }
  VTime buffer = gdi32::CreateCompatibleDC(screen)
  if buffer == 0 {
    user32::ReleaseDC(window, screen)
    return false
  }
  VTime bitmap = gdi32::CreateCompatibleBitmap(screen, width, height)
  if bitmap == 0 {
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }
  VTime background_brush = gdi32::CreateSolidBrush(background)
  if background_brush == 0 {
    gdi32::DeleteObject(bitmap)
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }
  VTime cross_brush = gdi32::CreateSolidBrush(color)
  if cross_brush == 0 {
    gdi32::DeleteObject(background_brush)
    gdi32::DeleteObject(bitmap)
    gdi32::DeleteDC(buffer)
    user32::ReleaseDC(window, screen)
    return false
  }

  VTime previous_bitmap = gdi32::SelectObject(buffer, bitmap)
  VTime previous_brush = gdi32::SelectObject(buffer, background_brush)
  VTime filled = gdi32::PatBlt(buffer, 0, 0, width, height, windows.PATCOPY)
  gdi32::SelectObject(buffer, previous_brush)
  VTime center_x = width / 2
  VTime center_y = height / 2
  previous_brush = gdi32::SelectObject(buffer, cross_brush)
  VTime horizontal = gdi32::PatBlt(buffer, center_x - 20, center_y, 41, 1, windows.PATCOPY)
  VTime vertical = gdi32::PatBlt(buffer, center_x, center_y - 20, 1, 41, windows.PATCOPY)
  gdi32::SelectObject(buffer, previous_brush)

  VTime copied = gdi32::BitBlt(screen, 0, 0, width, height, buffer, 0, 0, windows.SRCCOPY)
  gdi32::SelectObject(buffer, previous_bitmap)
  gdi32::DeleteObject(cross_brush)
  gdi32::DeleteObject(background_brush)
  gdi32::DeleteObject(bitmap)
  gdi32::DeleteDC(buffer)
  user32::ReleaseDC(window, screen)
  return ((filled and horizontal) and vertical) and copied
}
