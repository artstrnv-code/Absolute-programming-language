# Target-neutral graphics command buffer.
#
# A frame is [width, height, background_COLORREF, commands].  A command is
# [kind, payload], where the payload follows the corresponding winABS batch
# drawing shape.  This module deliberately does not own a window or a native
# graphics handle; platform adapters consume the command list.

func AVBool gfx._valid_color(AVInt color) {
  return (color >= 0) and (color <= 16777215)
}

func AVBool gfx._valid_frame(anys VTime frame) {
  if frame == NONE {
    return false
  }
  if std::len(frame) != 4 {
    return false
  }
  if (std::int(std::get(frame, 0)) <= 0) or (std::int(std::get(frame, 1)) <= 0) {
    return false
  }
  if gfx::_valid_color(std::int(std::get(frame, 2))) != true {
    return false
  }
  return std::get(frame, 3) != NONE
}

func anys VTime gfx.frame(AVInt width, AVInt height, AVInt background) {
  if ((width <= 0) or (height <= 0)) or (gfx::_valid_color(background) != true) {
    return NONE
  }
  return [width, height, background, []]
}

func anys VTime gfx.clear(anys VTime frame, AVInt background) {
  if gfx::_valid_frame(frame) != true {
    return NONE
  }
  if gfx::_valid_color(background) != true {
    return NONE
  }
  std::set(frame, 2, background)
  std::set(frame, 3, [])
  return frame
}

func anys VTime gfx.rect(anys VTime frame, AVInt x, AVInt y, AVInt width, AVInt height, AVInt color) {
  if gfx::_valid_frame(frame) != true {
    return NONE
  }
  if ((width <= 0) or (height <= 0)) or (gfx::_valid_color(color) != true) {
    return NONE
  }
  VTime commands = std::get(frame, 3)
  std::add(commands, ["rect", [x, y, width, height, color]])
  std::set(frame, 3, commands)
  return frame
}

func anys VTime gfx.line(anys VTime frame, AVInt x1, AVInt y1, AVInt x2, AVInt y2, AVInt color, AVInt pen_width) {
  if gfx::_valid_frame(frame) != true {
    return NONE
  }
  if (pen_width <= 0) or (gfx::_valid_color(color) != true) {
    return NONE
  }
  VTime commands = std::get(frame, 3)
  std::add(commands, ["line", [x1, y1, x2, y2, color, pen_width]])
  std::set(frame, 3, commands)
  return frame
}

func anys VTime gfx.ellipse(anys VTime frame, AVInt left, AVInt top, AVInt right, AVInt bottom, AVInt fill, AVInt outline, AVInt pen_width) {
  if gfx::_valid_frame(frame) != true {
    return NONE
  }
  if ((right <= left) or (bottom <= top)) or (pen_width <= 0) {
    return NONE
  }
  if (gfx::_valid_color(fill) != true) or (gfx::_valid_color(outline) != true) {
    return NONE
  }
  VTime commands = std::get(frame, 3)
  std::add(commands, ["ellipse", [left, top, right, bottom, fill, outline, pen_width]])
  std::set(frame, 3, commands)
  return frame
}

func anys VTime gfx.commands(anys VTime frame) {
  if gfx::_valid_frame(frame) != true {
    return NONE
  }
  return std::get(frame, 3)
}

func AVInt gfx.command_count(anys VTime frame) {
  if gfx::_valid_frame(frame) != true {
    return -1
  }
  return std::len(std::get(frame, 3))
}

func AVInt gfx.width(anys VTime frame) {
  if gfx::_valid_frame(frame) != true {
    return -1
  }
  return std::int(std::get(frame, 0))
}

func AVInt gfx.height(anys VTime frame) {
  if gfx::_valid_frame(frame) != true {
    return -1
  }
  return std::int(std::get(frame, 1))
}

func AVInt gfx.background(anys VTime frame) {
  if gfx::_valid_frame(frame) != true {
    return -1
  }
  return std::int(std::get(frame, 2))
}
