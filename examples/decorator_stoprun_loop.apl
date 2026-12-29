decorator halt_loop {
  out "before:"
  stoprun()
  run(decor)
  out "after"
}

AVInt std::main() {
  AVInt count = 0
  @halt_loop
  while (count < 3) (3) {
    out count
    count++
  }
  out "done"
  return 0
}
