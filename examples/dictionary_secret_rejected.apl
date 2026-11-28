AVInt std::main() {
  dict credentials {
    AVStr user = "alice"
    SASVStr token = "hidden"
  }
  out credentials[user]
  out credentials[token]
  return 0
}
