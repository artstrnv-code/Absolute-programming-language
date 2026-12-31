decorator quota {
  VTime fuel = 2
  VTime event = NONE
  while (true) (-1) {
    event = runstep(decor)
    if event["kind"] == "statement" {
      fuel--
    }
    if fuel < 0 {
      stoprun(-1)
    }
    if event["kind"] == "done" {
      break
    }
  }
}

@quota
func AVInt work() {
  AVInt count = 0
  while (count < 10) (-1) {
    count++
  }
  return count
}

AVInt std::main() {
  out work()
  return 0
}
