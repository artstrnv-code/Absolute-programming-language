# Local native TCP round-trip smoke test. The PowerShell harness provides the
# one-shot server; this program verifies connect/send/receive/close semantics.
include >> net

AVInt std::main() {
  VTime socket = net::connect("127.0.0.1", 38123)
  if socket == NONE {
    out "connect failed"
    return 1
  }

  net::send(socket, std::bytes("ping"))
  VTime reply = net::receive(socket, 64)
  if reply == NONE {
    out "receive failed"
    net::close(socket)
    return 1
  }

  out std::str(reply)
  net::close(socket)
  return 0
}
