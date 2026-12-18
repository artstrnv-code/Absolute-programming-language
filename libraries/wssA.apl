# Minimal WebSocket framing layer.
#
# This first slice implements the RFC6455 HTTP upgrade and bounded frames over
# the TLS-backed net contract.

include >> net
include >> bitops

func anys VTime wssA._target(AVStr path) {
  VTime target = path
  if target == "" {
    target = "/"
  }
  if target[0] != "/" {
    target = std::join(["/", target], "")
  }
  return target
}

func anys VTime wssA._valid_mask(anys VTime mask) {
  if std::len(mask) != 4 {
    return false
  }
  VTime index = 0
  while (index < 4) (-1) {
    VTime value = std::int(mask[index])
    if ((value == NONE) or (value < 0)) or (value > 255) {
      return false
    }
    index += 1
  }
  return true
}

func anys VTime wssA._read_upgrade(AVInt socket) {
  AVStr response = ""
  while (true) (-1) {
    # Read one byte at a time so the HTTP upgrade parser never consumes the
    # first WebSocket frame that may already be buffered by the peer.
    VTime chunk = net::receive(socket, 1)
    if chunk == NONE {
      return NONE
    }
    VTime text = std::encode("Str", chunk)
    if text == NONE {
      return NONE
    }
    response = std::join([response, text], "")
    if std::contains(response, "\r\n\r\n") {
      return response
    }
    if std::len(response) > 65536 {
      return NONE
    }
  }
  return NONE
}

func anys VTime wssA._upgrade_ok(AVStr response) {
  VTime lines = std::split(response, "\r\n")
  if std::len(lines) == 0 {
    return false
  }
  VTime status = std::split(std::get(lines, 0), " ")
  if std::len(status) < 2 {
    return false
  }
  return std::int(std::get(status, 1)) == 101
}

func anys VTime wssA._header_value(anys VTime lines, AVStr name) {
  pick (lines): line {
    VTime parts = std::split(line, ":")
    if std::len(parts) >= 2 {
      if (std::get(parts, 0) == name) or ((name == "Sec-WebSocket-Accept") and (std::get(parts, 0) == "sec-websocket-accept")) {
        return std::get(parts, 1)
      }
    }
  }
  return ""
}

func anys VTime wssA._base64(anys VTime data) {
  AVStr alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  AVStr result = ""
  AVInt index = 0
  while (index < std::len(data)) (-1) {
    AVInt remaining = std::len(data) - index
    AVInt a = std::int(data[index])
    AVInt b = 0
    AVInt c = 0
    if remaining > 1 {
      b = std::int(data[index + 1])
    }
    if remaining > 2 {
      c = std::int(data[index + 2])
    }
    result = std::join([result, alphabet[a / 4]], "")
    result = std::join([result, alphabet[((a % 4) * 16) + (b / 16)]], "")
    if remaining > 1 {
      result = std::join([result, alphabet[((b % 16) * 4) + (c / 64)]], "")
    } else {
      result = std::join([result, "="], "")
    }
    if remaining > 2 {
      result = std::join([result, alphabet[c % 64]], "")
    } else {
      result = std::join([result, "="], "")
    }
    index += 3
  }
  return result
}

func AVBool wssA._valid_upgrade(AVStr response, AVStr key) {
  if wssA::_upgrade_ok(response) != true {
    return false
  }
  VTime lines = std::split(response, "\r\n")
  VTime accept = wssA::_header_value(lines, "Sec-WebSocket-Accept")
  AVStr expected = wssA::_base64(std::sha1(std::bytes(std::join([
    key, "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
  ], ""))))
  return accept == expected
}

# Returns [socket_id, four-byte-mask]. The mask is supplied by the caller so
# applications can use their own random source until the standard random API
# grows a byte-buffer primitive.
func anys VTime wssA.open(AVStr host, AVInt port, AVStr path, AVStr key, anys VTime mask) {
  if wssA::_valid_mask(mask) != true {
    return NONE
  }
  VTime socket = net::tls_connect(host, port)
  if socket == NONE {
    return NONE
  }
  net::set_timeout(socket, 5000)
  VTime target = wssA::_target(path)
  AVStr request = std::join([
    "GET ", target, " HTTP/1.1\r\n",
    "Host: ", host, "\r\n",
    "Upgrade: websocket\r\n",
    "Connection: Upgrade\r\n",
    "Sec-WebSocket-Version: 13\r\n",
    "Sec-WebSocket-Key: ", key, "\r\n\r\n"
  ], "")
  VTime sent = net::send(socket, std::bytes(request))
  if sent == NONE {
    net::close(socket)
    return NONE
  }
  VTime response = wssA::_read_upgrade(socket)
  if response == NONE {
    net::close(socket)
    return NONE
  }
  if wssA::_valid_upgrade(response, key) != true {
    net::close(socket)
    return NONE
  }
  return [socket, mask]
}

func anys VTime wssA._masked(anys VTime payload, anys VTime mask) {
  VTime output = []
  VTime index = 0
  while (index < std::len(payload)) (-1) {
    VTime byte = std::int(payload[index])
    VTime mask_byte = std::int(mask[index % 4])
    std::add(output, bitops::bit_xor(byte, mask_byte))
    index += 1
  }
  return output
}

func anys VTime wssA._send_frame(anys VTime connection, AVInt opcode, AVBool final, AVBytes payload) {
  if std::len(connection) != 2 {
    return NONE
  }
  VTime length = std::len(payload)
  if ((opcode >= 8) and (length > 125)) or (length > 16777216) {
    return NONE
  }
  VTime mask = std::get(connection, 1)
  AVInt first = opcode
  if final {
    first += 128
  }
  VTime frame = [first]
  if length <= 125 {
    std::add(frame, 128 + length)
  } else if length <= 65535 {
    std::add(frame, 254)
    std::add(frame, length / 256)
    std::add(frame, length % 256)
  } else {
    std::add(frame, 255)
    AVInt divisor = 281474976710656
    AVInt remaining = length
    AVInt index = 0
    while (index < 8) (-1) {
      AVInt part_byte = remaining / divisor
      std::add(frame, part_byte % 256)
      remaining -= part_byte * divisor
      divisor /= 256
      index += 1
    }
  }
  pick(mask): mask_byte {
    std::add(frame, std::int(mask_byte))
  }
  VTime masked = wssA::_masked(payload, mask)
  pick(masked): byte {
    std::add(frame, byte)
  }
  return net::send(std::get(connection, 0), std::encode("Bytes", frame))
}

func anys VTime wssA._send_control(anys VTime connection, AVInt opcode, AVBytes payload) {
  return wssA::_send_frame(connection, opcode, true, payload)
}

func anys VTime wssA.send_text(anys VTime connection, AVStr text) {
  return wssA::_send_control(connection, 1, std::bytes(text))
}

func anys VTime wssA.ping(anys VTime connection, AVStr payload) {
  return wssA::_send_control(connection, 9, std::bytes(payload))
}

func anys VTime wssA.pong(anys VTime connection, AVStr payload) {
  return wssA::_send_control(connection, 10, std::bytes(payload))
}

# Returns [final, opcode, payload_bytes]. Frames are read exactly, including
# 16-bit and 64-bit payload length forms, and server masking is accepted.
func anys VTime wssA._read_exact(anys VTime connection, AVInt count) {
  VTime output = []
  while (std::len(output) < count) (-1) {
    VTime part = net::receive(std::get(connection, 0), count - std::len(output))
    if part == NONE {
      return NONE
    }
    pick(part): byte {
      std::add(output, byte)
    }
  }
  return output
}

func anys VTime wssA._read_uint(anys VTime encoded) {
  AVInt value = 0
  pick(encoded): byte {
    value = value * 256 + std::int(byte)
    if value > 16777216 {
      return NONE
    }
  }
  return value
}

func anys VTime wssA._receive_frame(anys VTime connection) {
  if std::len(connection) != 2 {
    return NONE
  }
  VTime frame = wssA::_read_exact(connection, 2)
  if frame == NONE {
    return NONE
  }
  VTime first = std::int(frame[0])
  VTime second = std::int(frame[1])
  AVBool final = (first / 128) == 1
  VTime opcode = first % 16
  VTime masked = second / 128
  VTime length = second % 128
  if length == 126 {
    VTime extended = wssA::_read_exact(connection, 2)
    if extended == NONE {
      return NONE
    }
    length = wssA::_read_uint(extended)
  } else if length == 127 {
    VTime extended = wssA::_read_exact(connection, 8)
    if extended == NONE {
      return NONE
    }
    length = wssA::_read_uint(extended)
  }
  if length > 16777216 {
    return NONE
  }
  VTime frame_mask = []
  if masked == 1 {
    frame_mask = wssA::_read_exact(connection, 4)
    if frame_mask == NONE {
      return NONE
    }
  }
  VTime payload = wssA::_read_exact(connection, length)
  if payload == NONE {
    return NONE
  }
  if masked == 1 {
    payload = wssA::_masked(payload, frame_mask)
  }
  return [final, opcode, std::encode("Bytes", payload)]
}

# Automatically answers RFC6455 ping frames and returns the next data/control
# frame to the caller. Explicit ping/pong helpers remain available below.
func anys VTime wssA.receive(anys VTime connection) {
  AVInt message_opcode = -1
  VTime message_payload = []
  while (true) (-1) {
    VTime message = wssA::_receive_frame(connection)
    if message == NONE {
      return NONE
    }
    AVBool final = std::get(message, 0)
    VTime opcode = std::get(message, 1)
    VTime payload = std::get(message, 2)
    if opcode == 9 {
      wssA::_send_control(connection, 10, payload)
      continue
    }
    if opcode == 10 {
      return [opcode, payload]
    }
    if opcode == 8 {
      return [opcode, payload]
    }
    if (opcode == 1) or (opcode == 2) {
      message_opcode = opcode
      message_payload = []
      pick(payload): byte {
        std::add(message_payload, byte)
      }
      if final {
        return [message_opcode, std::encode("Bytes", message_payload)]
      }
      continue
    }
    if (opcode == 0) and (message_opcode >= 0) {
      pick(payload): byte {
        std::add(message_payload, byte)
      }
      if final {
        return [message_opcode, std::encode("Bytes", message_payload)]
      }
      continue
    }
    return NONE
  }
  return NONE
}

func anys VTime wssA.receive_text(anys VTime connection) {
  VTime message = wssA::receive(connection)
  if message == NONE {
    return NONE
  }
  if std::get(message, 0) != 1 {
    return NONE
  }
  return std::encode("Str", std::get(message, 1))
}

func AVBool wssA.close(anys VTime connection) {
  if std::len(connection) != 2 {
    return false
  }
  VTime mask = std::get(connection, 1)
  VTime frame = [136, 128]
  pick(mask): mask_byte {
    std::add(frame, std::int(mask_byte))
  }
  VTime masked = wssA::_masked([], mask)
  pick(masked): byte {
    std::add(frame, byte)
  }
  net::send(std::get(connection, 0), std::encode("Bytes", frame))
  return net::close(std::get(connection, 0))
}
