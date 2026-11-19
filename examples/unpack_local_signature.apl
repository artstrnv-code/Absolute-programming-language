struct message {
  List m = []
  AVStr sep = " "
  AVStr end = "\n"

  unpack Arg {
    values = m
    sep = sep
    end = end
  }
}

func anys VTime display(anys VTime end, anys VTime values, anys VTime sep) {
  out values[0]
  out sep
  out values[1]
  out end
}

AVInt std::main() {
  message my_message = message()
  my_message.m = ["local", "signature"]
  display($my_message)
  return 0
}
