station depot {
}

thread parent {
  AVInt child_id = 0
  AVStr result = ""
  start depot
  child_id = threads::spawn("child")
  threads::join(child_id)
  result = threads::status(child_id)
  out result
  out "\n"
}

thread child {
  start depot
}
