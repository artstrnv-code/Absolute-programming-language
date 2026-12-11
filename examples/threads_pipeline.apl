station depot {
  links inbox
}

station inbox {
  write List messages = ["A", "B"]
}

thread parent {
  AVInt child_id = 0
  start depot
  child_id = threads::spawn("worker")
  threads::join(child_id)
  out "joined\n"
}

thread worker {
  List cargo = []
  start depot
  go inbox when messages != NONE
  threads::clear(cargo)
  threads::take(cargo, messages)
  VTime item = std::pop(cargo)
  threads::put(cargo, messages)
  out item
  out "\n"
}
