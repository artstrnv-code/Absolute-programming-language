decorator trace_steps {
  VTime event = NONE
  while (true) (-1) {
    event = runstep(decor)
    out event["kind"]
    out " "
    out event["name"]
    out "\n"
    if event["kind"] == "done" {
      break
    }
  }
}

@trace_steps
func AVInt counted(AVInt limit) {
  AVInt counter = 0
  while (counter < limit) (-1) {
    counter += 1
  }
  return counter
}

AVInt std::main() {
  AVInt result = counted(3)
  out "result: "
  out result
  out "\n"
  return 0
}
