station inbox {
  read AVStr message = "hello"
}

thread reader {
  AVStr cargo = NONE
  start inbox
  threads::copy(cargo, message)
  out cargo
  out message
}
