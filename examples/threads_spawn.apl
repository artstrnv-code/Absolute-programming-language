station depot {
}

thread launcher {
  start depot
  threads::spawn("worker")
  out "L"
}

thread worker {
  start depot
  out "W"
}
