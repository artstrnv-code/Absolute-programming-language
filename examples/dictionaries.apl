AVInt std::main() {
  dict settings {
    AVInt retries = 2 => 3 => 4
    AVStr greeting = "hello"
    SASVStr token = "hidden"
  }

  out settings[retries]
  std::lock(settings)
  out settings[retries]
  std::unlock(settings)
  out settings[retries]
  out "\n"

  std::keypl(settings, 7, "numeric key")
  out settings[7]
  out "\n"
  AVStr key = "greeting"
  out settings[(key)]
  out "\n"
  out settings[missing] == NONE
  out "\n"
  out std::get(settings, "missing", 99)
  out "\n"
  return 0
}
