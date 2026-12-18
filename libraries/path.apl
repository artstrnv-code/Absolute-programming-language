# Small platform-aware path helpers. They accept either slash spelling and
# return the host separator for joined paths.

include >> sys
include >> console

func AVBool path._separator(AVStr value) {
  return (value == "/") or (value == "\\")
}

func anys VTime path.normalize(AVStr value) {
  AVStr replaced = con::replace(value, "\\", "/")
  AVBool absolute = false
  if std::len(replaced) > 0 {
    absolute = replaced[0] == "/"
  }
  List parts = std::split(replaced, "/")
  List clean = []
  pick (parts): part {
    if (part != "") and (part != ".") {
      if part == ".." {
        AVBool consumed = false
        if std::len(clean) > 0 {
          VTime previous = std::get(clean, std::len(clean) - 1)
          if previous != ".." {
            std::pop(clean)
            consumed = true
          }
        }
        if (consumed != true) and (absolute != true) {
          std::add(clean, part)
        }
      } else {
        std::add(clean, part)
      }
    }
  }
  AVStr joined = std::join(clean, "/")
  if absolute {
    if joined == "" {
      return "/"
    }
    return std::join(["/", joined], "")
  }
  if joined == "" {
    return "."
  }
  return joined
}

func AVBool path.is_absolute(AVStr value) {
  AVStr normalized = con::replace(value, "\\", "/")
  if (std::len(normalized) > 0) and (normalized[0] == "/") {
    return true
  }
  if ((std::len(normalized) > 2) and (normalized[1] == ":")) and (normalized[2] == "/") {
    return true
  }
  return false
}

func AVStr path.join(List parts) {
  return path.normalize(std::join(parts, sys::path_separator()))
}

func AVStr path.basename(AVStr value) {
  AVStr normalized = con::replace(value, "\\", "/")
  List parts = std::split(normalized, "/")
  AVInt index = std::len(parts) - 1
  while (index >= 0) (-1) {
    VTime item = std::get(parts, index)
    if item != "" {
      return item
    }
    index -= 1
  }
  return ""
}

func AVStr path.dirname(AVStr value) {
  AVStr normalized = con::replace(value, "\\", "/")
  List parts = std::split(normalized, "/")
  AVInt index = std::len(parts) - 1
  while (index >= 0) (-1) {
    if std::get(parts, index) != "" {
      break
    }
    index -= 1
  }
  if index <= 0 {
    if (std::len(parts) > 1) and (std::get(parts, 0) == "") {
      return "/"
    }
    return ""
  }
  List parent = []
  AVInt cursor = 0
  while (cursor < index) (-1) {
    std::add(parent, std::get(parts, cursor))
    cursor += 1
  }
  AVStr result = std::join(parent, "/")
  if (result == "") and (std::get(parts, 0) == "") {
    return "/"
  }
  return result
}

func AVStr path.extension(AVStr value) {
  AVStr base = path.basename(value)
  List parts = std::split(base, ".")
  if std::len(parts) <= 1 {
    return ""
  }
  if std::get(parts, 0) == "" {
    return ""
  }
  return std::get(parts, std::len(parts) - 1)
}

func AVStr path.stem(AVStr value) {
  AVStr base = path.basename(value)
  List parts = std::split(base, ".")
  if std::len(parts) <= 1 {
    return base
  }
  if std::get(parts, 0) == "" {
    return base
  }
  std::pop(parts)
  return std::join(parts, ".")
}
