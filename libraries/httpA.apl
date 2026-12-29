# Text HTTP/1.1 client built on the raw TCP `net` contract.
#
# The result of request/get is [status_code, header_lines, text_body].
# Header lines retain their wire spelling (`Name: value`) so callers can
# choose their own case and duplicate-header policy.

include >> net

func anys VTime httpA._target(AVStr path) {
  VTime target = path
  if target == "" {
    target = "/"
  }
  if target[0] != "/" {
    target = std::join(["/", target], "")
  }
  return target
}

func anys VTime httpA._read_response(AVInt socket) {
  AVStr response = ""
  while (true) (-1) {
  VTime chunk = net::receive(socket, 1048576)
    if chunk == NONE {
      break
    }
    VTime text = std::encode("Str", chunk)
    if text == NONE {
      return NONE
    }
    response = std::join([response, text], "")
    if std::len(response) > 16777216 {
      return NONE
    }
  }
  return response
}

func anys VTime httpA._header_value(List headers, AVStr name) {
  pick (headers): line {
    VTime parts = std::split(line, ":")
    if std::len(parts) >= 2 {
      if std::get(parts, 0) == name {
        return std::get(parts, 1)
      }
    }
  }
  return ""
}

func anys VTime httpA._hex_digit(AVStr value) {
  AVInt code = std::ord(value)
  if (code >= 48) and (code <= 57) {
    return code - 48
  }
  if (code >= 65) and (code <= 70) {
    return code - 55
  }
  if (code >= 97) and (code <= 102) {
    return code - 87
  }
  return NONE
}

func anys VTime httpA._hex_number(AVStr value) {
  AVInt result = 0
  AVInt index = 0
  while (index < std::len(value)) (-1) {
    VTime digit = httpA::_hex_digit(value[index])
    if digit == NONE {
      return NONE
    }
    result = result * 16 + digit
    index += 1
  }
  return result
}

func anys VTime httpA._decode_chunked(anys VTime body) {
  VTime lines = std::split(body, "\r\n")
  AVStr decoded = ""
  AVInt index = 0
  while (index < std::len(lines)) (-1) {
    VTime size_line = std::get(lines, index)
    VTime size_parts = std::split(size_line, ";")
    VTime size = httpA::_hex_number(std::get(size_parts, 0))
    if size == NONE {
      return NONE
    }
    index += 1
    if size == 0 {
      return decoded
    }
    if index >= std::len(lines) {
      return NONE
    }
    VTime chunk = std::get(lines, index)
    if std::len(std::bytes(chunk)) != size {
      return NONE
    }
    decoded = std::join([decoded, chunk], "")
    index += 1
  }
  return NONE
}

func anys VTime httpA._decode_chunked_lines(anys VTime lines) {
  AVStr decoded = ""
  AVInt index = 0
  while (index < std::len(lines)) (-1) {
    VTime size_parts = std::split(std::get(lines, index), ";")
    VTime size = httpA::_hex_number(std::get(size_parts, 0))
    if size == NONE {
      return NONE
    }
    index += 1
    if size == 0 {
      return decoded
    }
    if index >= std::len(lines) {
      return NONE
    }
    VTime chunk = std::get(lines, index)
    if std::len(std::bytes(chunk)) != size {
      return NONE
    }
    decoded = std::join([decoded, chunk], "")
    index += 1
  }
  return NONE
}

func anys VTime httpA._parse_response(AVStr response) {
  VTime lines = std::split(response, "\r\n")
  if std::len(lines) == 0 {
    return [NONE, [], ""]
  }

  VTime status_line = std::get(lines, 0)
  VTime status_parts = std::split(status_line, " ")
  VTime status = NONE
  if std::len(status_parts) >= 2 {
    status = std::int(std::get(status_parts, 1))
  }

  List headers = []
  VTime body = ""
  AVBool body_started = false
  VTime body_lines = []
  VTime index = 1
  while (index < std::len(lines)) (-1) {
    VTime line = std::get(lines, index)
    if body_started {
      # Some peers leave an additional empty line after the header separator.
      # It is framing, not part of the entity body.
      if (line != "") or (std::len(body_lines) > 0) {
        std::add(body_lines, line)
        body = std::join([body, line], "\r\n")
      }
    } else if line == "" {
      body_started = true
    } else {
      std::add(headers, line)
    }
    index += 1
  }
  if std::len(body) >= 2 {
    if body[:2] == "\r\n" {
      body = body[2:]
      if std::len(body_lines) > 0 {
        body_lines = body_lines[1:]
      }
    }
  }
  VTime transfer = httpA::_header_value(headers, "Transfer-Encoding")
  if transfer == "" {
    transfer = httpA::_header_value(headers, "transfer-encoding")
  }
  if std::contains(transfer, "chunked") {
    return [status, headers, httpA::_decode_chunked_lines(body_lines)]
  }
  return [status, headers, body]
}

func anys VTime httpA._request(AVStr method, AVStr host, AVInt port, AVStr path, List headers, AVStr body, AVBool secure) {
  VTime socket = NONE
  if secure {
    socket = net::tls_connect(host, port)
  } else {
    socket = net::connect(host, port)
  }
  if socket == NONE {
    return NONE
  }
  net::set_timeout(socket, 5000)

  VTime target = httpA::_target(path)
  List request_parts = [method, " ", target, " HTTP/1.1\r\n"]
  std::add(request_parts, std::join(["Host: ", host, "\r\n"], ""))
  std::add(request_parts, "Connection: close\r\n")
  pick (headers): header {
    std::add(request_parts, std::join([std::str(header), "\r\n"], ""))
  }
  if body != "" {
    std::add(request_parts, std::join(["Content-Length: ", std::str(std::len(std::bytes(body))), "\r\n"], ""))
  }
  std::add(request_parts, "\r\n")
  if body != "" {
    std::add(request_parts, body)
  }

  VTime request_text = std::join(request_parts, "")
  VTime sent = net::send(socket, std::bytes(request_text))
  if sent == NONE {
    net::close(socket)
    return NONE
  }
  VTime response = httpA::_read_response(socket)
  net::close(socket)
  if response == NONE {
    return NONE
  }
  return httpA::_parse_response(response)
}

func anys VTime httpA.request(AVStr method, AVStr host, AVInt port, AVStr path, List headers, AVStr body) {
  return httpA::_request(method, host, port, path, headers, body, false)
}

func anys VTime httpA.secure_request(AVStr method, AVStr host, AVInt port, AVStr path, List headers, AVStr body) {
  return httpA::_request(method, host, port, path, headers, body, true)
}

func anys VTime httpA.get(AVStr host, AVInt port, AVStr path) {
  return httpA::request("GET", host, port, path, [], "")
}

func anys VTime httpA.post(AVStr host, AVInt port, AVStr path, AVStr body) {
  return httpA::request("POST", host, port, path, ["Content-Type: text/plain; charset=utf-8"], body)
}

func anys VTime httpA.https_get(AVStr host, AVInt port, AVStr path) {
  return httpA::secure_request("GET", host, port, path, [], "")
}

func anys VTime httpA.https_post(AVStr host, AVInt port, AVStr path, AVStr body) {
  return httpA::secure_request("POST", host, port, path, ["Content-Type: text/plain; charset=utf-8"], body)
}
