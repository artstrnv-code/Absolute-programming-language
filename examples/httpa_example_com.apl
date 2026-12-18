include >> httpA

AVInt std::main() {
  VTime response = httpA::get("example.com", 80, "/")
  if response == NONE {
    out "request failed"
    return 1
  }
  out std::get(response, 0)
  out std::get(response, 2)
  return 0
}
