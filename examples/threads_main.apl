AVInt std::main() {
  out "Starting trains\n"
  return 0
}

station depot {
  links inbox
}

station inbox {
  write AVBool ready = false
  write AVInt payload = 0
}

thread consumer {
  start depot
  go inbox when ready == true
  out payload
}

thread producer {
  start inbox
  payload = 42
  ready = true
}
