# Portable process and host information. Values are deliberately public:
# callers can choose whether exposing a path or environment value is suitable.

func anys VTime sys.cwd() {
  return host::cwd()
}

func anys VTime sys.env(AVStr name) {
  return host::env(name)
}

func AVStr sys.os() {
  return host::os()
}

func AVStr sys.arch() {
  return host::arch()
}

func AVInt sys.cpu_count() {
  return host::cpu_count()
}

func AVInt sys.pid() {
  return host::pid()
}

func AVStr sys.hostname() {
  return host::hostname()
}

func AVStr sys.executable() {
  return host::executable()
}

func AVStr sys.temp_dir() {
  return host::temp_dir()
}

func AVStr sys.path_separator() {
  return host::path_separator()
}
