ASVInt token = 12

AVInt std::main() {
  secret::AUTO_VISIBLE_INT(token, 0, 2) {
    TIMED_IF (token >= 10) {
      VISIBLE = 2
    } else {
      VISIBLE = 0
    }
  }
  out secret::READ_VISIBLE_INT(token)
  secret::SET_VISIBLE_NONE(token)
  secretup(token)
  return 0
}
