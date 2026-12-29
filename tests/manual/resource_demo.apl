include >> resource

AVInt std::main() {
  out resource::read("assets/hello.txt")
  out resource::exists("assets/hello.txt")
  out resource::size("assets/hello.txt")
  return 0
}
