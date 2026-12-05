station inbox {
  write AVStr published = NONE
}

thread publisher {
  AVStr cargo = "before"
  start inbox
  threads::snapshot(cargo, published)
  cargo = "after"
  out published
  out " / "
  out cargo
  out "\n"
}
