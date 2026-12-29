data::read("force", "apd_demo.apd")

AVInt x = 8
AVStr message = "default"
List values = [0]
dict limits {
  AVInt low = 0 => -1
  AVInt high = 0 => 1
}

AVInt std::main() {
  out x
  out message
  out values
  out limits
  return 0
}
