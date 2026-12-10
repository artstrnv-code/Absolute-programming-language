station depot {
}

thread parent {
  AVInt child_id = 0
  start depot

  child_id = threads::spawn("child")
  threads::join(child_id)
  out "parent resumed\n"
}

thread child {
  start depot
  out "child finished\n"
}
