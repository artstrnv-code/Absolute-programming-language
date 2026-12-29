decorator trace_loop {
  out "begin "
  out decor
  out ":"
  run(decor)
  out ":end"
}

AVInt std::main() {
  AVInt count = 2
  @trace_loop
  while (count > 0) (3) {
    out count
    count--
  }
  return 0
}
