include >> path

AVInt std::main() {
  out path::normalize("a/./b/../c")
  out "\n"
  out path::join(["a", "b", "file.txt"])
  out "\n"
  out path::basename("/tmp/archive.tar.gz")
  out "\n"
  out path::dirname("/tmp/archive.tar.gz")
  out "\n"
  out path::extension("/tmp/archive.tar.gz")
  out "\n"
  out path::stem("/tmp/archive.tar.gz")
  out "\n"
  return 0
}
