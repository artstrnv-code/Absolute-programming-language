include >> data

AVInt std::main() {
  AVInt x = data::getline(0, "apd_demo.apd")
  AVStr s = data::getline(1, "apd_demo.apd")
  out x
  out s
  return 0
}
