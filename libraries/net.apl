# Experimental raw networking contract.
#
# The Rust host owns the socket table; this APL layer only exposes the stable
# typed namespace used by applications and future httpA/wssA libraries.

func anys VTime net.connect(AVStr host, AVInt port) {
  return std::net_connect(host, port)
}

# TLS uses the operating-system certificate store and hostname verification.
func anys VTime net.tls_connect(AVStr host, AVInt port) {
  return std::net_tls_connect(host, port)
}

func anys VTime net.listen(AVStr host, AVInt port) {
  return std::net_listen(host, port)
}

func anys VTime net.accept(AVInt listener) {
  return std::net_accept(listener)
}

func anys VTime net.send(AVInt socket, AVBytes payload) {
  return std::net_send(socket, payload)
}

func anys VTime net.receive(AVInt socket, AVInt limit) {
  return std::net_receive(socket, limit)
}

func AVBool net.close(AVInt socket) {
  return std::net_close(socket)
}

func AVBool net.set_timeout(AVInt socket, AVInt milliseconds) {
  return std::net_set_timeout(socket, milliseconds)
}
