include >> fs

AVInt std::main() {
  AVStr path = "apl_fs_example.txt"
  fs::write(path, "hello")
  fs::append(path, "\nworld")
  out fs::read(path)
  fs::remove(path)
  return 0
}
