include >> classes

class Vault {
  ASVStr secret_value = "hidden"

  func anys VTime __init__() {
  }

  func anys VTime __out__() {
    out self.secret_value
  }
}

AVInt std::main() {
  Vault vault = Vault()
  out vault
  return 0
}
