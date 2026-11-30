include >> winABS

AVInt std::main() {
  Pipe pipe = Pipe()
  out pipe.open(false)
  out "\n"
  AVBytes payload = std::bytes("APL pipe")
  out pipe.write(payload) == std::len(payload)
  out "\n"
  out pipe.read(32) == payload
  out "\n"
  out pipe.close_writer()
  out "\n"
  out pipe.read(32) == std::bytes("")
  out "\n"
  out pipe.close_reader()
  out "\n"
  out pipe.close()
  return 0
}
