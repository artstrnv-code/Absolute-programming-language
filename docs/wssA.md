# wssA

`wssA` is the minimal TLS-backed WebSocket layer above `net`. It performs the
platform TLS handshake (Windows OS provider, Linux Rustls with bundled roots), then performs the
HTTP Upgrade, sends masked client frames, receives data/control frames, and
closes the connection.

```apl
include >> wssA

AVInt std::main() {
  VTime socket = wssA::open(
    "ws.postman-echo.com", 443, "/raw", "dGhlIHNhbXBsZSBub25jZQ==",
    [18, 52, 86, 120]
  )
  if socket == NONE {
    return 1
  }
  wssA::send_text(socket, "hello")
  wssA::ping(socket, "heartbeat")
  out wssA::receive(socket)
  wssA::close(socket)
  return 0
}
```

Data frames may use the normal, 16-bit, or 64-bit RFC6455 length forms up to a
16 MiB safety limit. Incoming fragmented text and binary messages are joined
through continuation frames. Control frames are limited to the RFC6455 125-byte
limit; incoming ping frames are answered automatically, while `ping` and `pong`
helpers are also available. Client messages are sent as one unfragmented frame,
and callers still provide the four-byte masking key explicitly.

`open` uses certificate and hostname verification from the platform TLS
provider and checks the RFC6455 `Sec-WebSocket-Accept` value derived from the
caller's key.
A failed TLS or Upgrade validation returns `NONE` or a runtime error; there is
no insecure verification bypass in the APL API.
