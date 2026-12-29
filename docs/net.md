# `net` — raw networking contract

Status: `TCP native` — the portable and native executable runtimes expose the
same raw socket contract. Higher-level protocol libraries remain separate work.

The package is intentionally lower-level than HTTP. It exposes byte transport,
TLS, and stable capability IDs; protocol policy stays in `httpA` and `wssA`.

```apl
include >> net

VTime socket = net::connect("127.0.0.1", 8080)
VTime sent = net::send(socket, std::bytes("hello"))
VTime reply = net::receive(socket, 4096)
net::close(socket)
```

For encrypted transport, use `tls_connect(host, port)`. The provider checks the
certificate chain and hostname. Windows uses the OS TLS provider; Linux uses
Rustls with bundled `webpki-roots`. Failures return `NONE` or a runtime error,
and there is no insecure bypass in APL.

The listener side follows the same handle model:

```apl
VTime listener = net::listen("127.0.0.1", 8080)
VTime client = net::accept(listener)
```

Datagrams use an explicitly separate capability type:

```apl
VTime socket = net::udp_bind("127.0.0.1", 0)
net::set_timeout(socket, 5000)
net::udp_send_to(socket, "127.0.0.1", 9000, std::bytes("hello"))
VTime packet = net::udp_receive_from(socket, 4096)
# packet is [Bytes payload, Str sender_address, Int sender_port]
net::close(socket)
```

## Contract

- `connect(host, port)` returns a connection ID or `NONE` on ordinary OS
  connection failure.
- `tls_connect(host, port)` returns a TLS connection ID after certificate and
  hostname verification, or `NONE` when the connection cannot be established.
- `listen(host, port)` returns a listener ID or `NONE` on bind failure.
- `accept(listener)` returns a new connection ID or `NONE` when no connection
  can be accepted.
- `send(socket, bytes)` will return the number of bytes sent.
- `receive(socket, limit)` will return `Bytes`; EOF is represented by `NONE`.
- `close(socket)` releases the capability and returns `Bool`.
- `set_timeout(socket, milliseconds)` configures bounded blocking operations.
- `udp_bind(host, port)` returns a datagram ID; port `0` asks the OS for an
  ephemeral local port.
- `udp_send_to(socket, host, port, bytes)` returns the number of bytes sent.
- `udp_receive_from(socket, limit)` returns `[Bytes, Str, Int]` containing the
  payload, sender address, and sender port; `NONE` means no packet arrived
  before the configured timeout.

All handles are runtime-owned IDs. Raw OS addresses never become APL values.
`connect` uses DNS resolution and a bounded connection timeout;
`listen`/`accept` and UDP use host-owned socket IDs. Higher-level protocols
remain separate additions.

Native builds use runtime-owned socket IDs as well. The IDs are local to one
process and never expose a raw OS pointer or address to APL. For a source
checkout, build the module artifact before running or compiling the example:

```powershell
apl build-lib .\libraries\net.apl .\examples\libraries\net.aplmod
apl run .\examples\net_example_com.apl
abs build .\examples\net_example_com.apl
```

The native ABI has dedicated implementations for `connect`, `tls_connect`, `listen`,
`accept`, `send`, `receive`, `udp_bind`, `udp_send_to`, `udp_receive_from`,
`close`, and `set_timeout`. A native round-trip
smoke test is kept in `examples/net_native_roundtrip.apl`.

## Security boundary

The raw API accepts public (`AV`) host, port, and payload values only. `ASV`
and `SASV` values must not cross the network implicitly. TLS is an explicit
transport boundary rather than a generic `send` escape hatch; in particular,
SASV remains prohibited from ordinary network operations.
