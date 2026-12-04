station source {
  write List message = ["hello"]
  links sink
}

station sink {
  write List received = []
}

thread courier {
  List cargo = []
  start source
  threads::clear(cargo)
  threads::take(cargo, message)
  go sink
  threads::clear(received)
  threads::put(cargo, received)
  out received[0]
  out "\n"
}
