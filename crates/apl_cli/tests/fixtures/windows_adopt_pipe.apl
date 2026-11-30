include >> windows
include >> raw_memory

func AVInt read_handle(anys VTime pointer) {
  AVBytes encoded = memory::read(pointer, 0, 8)
  AVInt value = 0
  AVInt factor = 1
  AVInt index = 0
  while (index < 8) (8) {
    value += std::int(encoded[index]) * factor
    if index < 7 {
      factor *= 256
    }
    index += 1
  }
  return value
}

AVInt std::main() {
  VTime reader_slot = memory::malloc(8)
  VTime writer_slot = memory::malloc(8)
  out kernel32::CreatePipe(reader_slot, writer_slot, 0, 0)
  AVInt raw_reader = read_handle(reader_slot)
  AVInt raw_writer = read_handle(writer_slot)
  out (raw_reader > 0) and (raw_writer > 0)

  VTime reader = windows::adopt_handle(raw_reader)
  VTime writer = windows::adopt_handle(raw_writer)
  out memory::where(reader, 0) == raw_reader
  out memory::where(writer, 0) == raw_writer
  out kernel32::CloseHandle(reader)
  out windows::retire(reader)
  out kernel32::CloseHandle(writer)
  out windows::retire(writer)
  return 0
}
