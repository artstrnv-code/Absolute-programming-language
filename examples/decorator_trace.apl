decorator trace {
  out "start "
  out decor
  out "\n"
  run(decor)
  out "done "
  out decor
  out "\n"
}

@trace
func AVInt work() {
  return 7
}

AVInt std::main() {
  out work()
  return 0
}
