ASVInt token = 12

AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    TIMED_IF (token >= 0) {
      VISIBLE = true
    } else if (token >= 10) {
      VISIBLE = false
    } else {
      VISIBLE = false
    }
  }
  AVBool visible = secret::READ_VISIBLE_FLAG(token)
  out visible
  return 0
}
