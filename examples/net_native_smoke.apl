# Native-link smoke test for the raw TCP ABI. Port 1 is intentionally closed
# in the test environment, so this exercises symbol linkage and failure handling
# without depending on an external network service.
include >> net

AVInt std::main() {
  VTime socket = net::connect("127.0.0.1", 1)
  if socket == NONE {
    out "net native linked"
    return 0
  }

  net::close(socket)
  out "net native linked"
  return 0
}
