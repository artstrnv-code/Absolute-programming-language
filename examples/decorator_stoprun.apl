decorator deny {
  stoprun("quota ended")
}

decorator deny_none {
  stoprun()
}

@deny
func AVStr named() {
  out "should not run"
  return "unexpected"
}

@deny_none
func anys VTime empty() {
  out "should not run"
  return 7
}

AVInt std::main() {
  out named()
  out ":"
  out empty() == NONE
  return 0
}
