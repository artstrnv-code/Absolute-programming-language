include >> fs

AVInt std::main() {
  ASVStr token = "hidden"
  fs::write("must_not_exist.txt", token)
  return 0
}
