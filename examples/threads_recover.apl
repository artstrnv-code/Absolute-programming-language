station depot {
  write List received = []
}

thread parent {
  AVInt child_id = 0
  start depot
  threads::clear(received)
  child_id = threads::spawn("child")
  threads::cancel(child_id)
  threads::join(child_id)
  threads::recover(child_id, "cargo", received)
  out received[0]
  out "\n"
}

thread child {
  List cargo = ["saved"]
  start depot
}
