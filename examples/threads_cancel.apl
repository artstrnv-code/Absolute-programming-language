station depot {
}

thread parent {
  AVInt child_id = 0
  start depot
  child_id = threads::spawn("child")
  threads::cancel(child_id)
  threads::join(child_id)
  out "parent finished\n"
}

thread child {
  start depot
  out "initial child finished\n"
}
