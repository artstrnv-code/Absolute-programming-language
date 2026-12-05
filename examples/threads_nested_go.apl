station depot {
  links inbox
}

station inbox {
  write AVBool ready = false
  write AVInt value = 0
}

thread consumer {
  start depot
  if true {
    VTime prefix = "received: "
    go inbox when ready == true
    out prefix
    out value
    out "\n"
  }
}

thread producer {
  start inbox
  value = 42
  ready = true
}
