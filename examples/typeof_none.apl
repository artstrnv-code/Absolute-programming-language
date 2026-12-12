AVInt std::main() {
  AVInt value = std::int(NONE)
  AVStr declared_type = ""
  AVStr protection = ""
  declared_type, protection = info(value)
  out declared_type
  out "/"
  out std::typeof(value)
  out "\n"
  return 0
}
