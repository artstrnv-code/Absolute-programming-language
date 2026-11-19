include >> con

struct message {
  List m = []
  AVStr sep = " "
  AVStr end = "\n"

  unpack Arg {
    end = end
    values = m
    sep = sep
  }
}

AVInt std::main() {
  message my_message = message()
  my_message.m = ["hello", "world", 123]
  my_message.sep = "-"
  con::print($my_message)
  return 0
}
