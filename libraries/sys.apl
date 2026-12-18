# Portable process and host information. Values are deliberately public:
# callers can choose whether exposing a path or environment value is suitable.

func anys VTime sys.cwd() {
  return std::sys_cwd()
}

func anys VTime sys.env(AVStr name) {
  return std::sys_env(name)
}

func AVStr sys.os() {
  return std::sys_os()
}

func AVStr sys.arch() {
  return std::sys_arch()
}

func AVInt sys.cpu_count() {
  return std::sys_cpu_count()
}

func AVStr sys.path_separator() {
  return std::sys_path_separator()
}
