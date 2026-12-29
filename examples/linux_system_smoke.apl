# Cross-platform Linux native smoke test for the system-facing libraries.
# It deliberately exercises the same contracts used by the portable package:
# filesystem, tracked memory, process capture, host identity, and paths.
include >> fs
include >> raw_memory
include >> process
include >> sys
include >> path

AVInt std::main() {
  AVStr root = "build/linux-system-smoke"
  fs::mkdir(root)
  AVStr file = path::join([root, "payload.bin"])
  fs::write(file, "APL")

  AVBool exists = fs::exists(file)
  AVBytes disk = fs::read_bytes(file)

  VTime pointer = memory::malloc(8)
  memory::write(pointer, 0, std::bytes("APL"))
  VTime resized = memory::realloc(pointer, 16)
  AVBytes heap = memory::read(resized, 0, 3)
  memory::mark(resized)
  memory::free()

  VTime child = proc::run("printf", ["linux-process-ok"], "", "")

  out sys::os()
  out sys::arch()
  out path::basename(file)
  out exists
  out std::str(disk)
  out std::str(heap)
  out std::get(child, 1)

  fs::remove(file)
  return 0
}
