# httpA

`httpA` is the first protocol layer above the raw `net` library. It is a
small, text-oriented HTTP/1.1 client. It deliberately does not pretend to be
a browser, a cookie jar, or a full HTTP framework.

```apl
include >> httpA

AVInt std::main() {
  VTime response = httpA::get("example.com", 80, "/")
  if response == NONE {
    out "request failed"
    return 1
  }
  out std::get(response, 0)
  out std::get(response, 2)
  return 0
}
```

The result is `[status_code, header_lines, text_body]`. Header lines retain
their original `Name: value` form. `get` and `post` close the TCP connection
after reading the response and use `Connection: close`. This keeps the first
API deterministic while still decoding `Transfer-Encoding: chunked` bodies.

`request(method, host, port, path, headers, body)` accepts an explicit list of
header lines. `secure_request` is the TLS equivalent; `https_get` and
`https_post` are convenience wrappers. `post` adds a text content type. The
client limits a response to 16 MiB and uses a five-second socket timeout.
Redirects, cookies, compression, HTTP/2, and persistent connection pooling
remain outside this minimal layer.

The implementation runs on both the portable host runtime and native
executables because it is ordinary APL layered over `net`. Response bytes are
decoded strictly as UTF-8; invalid UTF-8 makes the request return `NONE`.
