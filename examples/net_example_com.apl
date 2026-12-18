# Minimal raw TCP smoke test. It performs an ordinary HTTP/1.0 request over
# the host-backed net contract; HTTPS belongs to the later httpA/wssA layer.
include >> net

AVInt std::main() {
  VTime socket = net::connect("example.com", 80)
  if socket == NONE {
    out "connect failed"
    return 1
  }

  AVBytes request = std::bytes("GET / HTTP/1.0\r\nHost: example.com\r\nConnection: close\r\n\r\n")
  net::send(socket, request)
  VTime response = net::receive(socket, 4096)
  if response == NONE {
    out "no response"
  } else {
    # `receive` deliberately returns raw Bytes; text decoding belongs to a
    # higher-level protocol/helper.
    out response
  }

  net::close(socket)
  return 0
}
