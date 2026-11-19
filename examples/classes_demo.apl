include >> classes

class Message {
  AVStr text = ""

  func anys VTime __init__(anys VTime text) {
    self.text = text
  }

  func anys VTime value() {
    return self.text
  }

  func anys VTime __out__() {
    out self.value()
  }
}

class LoudMessage {
  class::inheritance "Message"

  func anys VTime __init__(anys VTime text) {
    self.text = text
  }

  override func value() {
    return self.text + "!"
  }
}

AVInt std::main() {
  Message message = LoudMessage("APL")
  VTime alias = message
  out message
  out "\nidentity: "
  out classes::id(message) == classes::id(alias)
  return 0
}
