# Capability surface for tracked raw memory. These declarations are recognized
# as runtime intrinsics only when this module is included.

func anys VTime memory.malloc(anys VTime size) {
  return NONE
}

# Resize a malloc-owned allocation while preserving its tracked pointer ID.
# Existing bytes are preserved up to the new size and new bytes are zeroed.
func anys VTime memory.realloc(anys VTime pointer, anys VTime size) {
  return NONE
}

func anys VTime memory.load(anys VTime address, anys VTime size, anys VTime permissions, anys VTime abi) {
  return NONE
}

func anys VTime memory.mark(anys VTime pointer) {
  return NONE
}

func anys VTime memory.free() {
  return NONE
}

func anys VTime memory.where(anys VTime source, anys VTime selector) {
  return NONE
}

func anys VTime memory.read(anys VTime pointer, anys VTime offset, anys VTime count) {
  return NONE
}

func anys VTime memory.write(anys VTime pointer, anys VTime offset, anys VTime value) {
  return NONE
}

# Write the low 1, 2, 4, or 8 bytes of an integer in little-endian order.
# This is the primitive used by system libraries to lay out native structures.
func anys VTime memory.write_le(anys VTime pointer, anys VTime offset, anys VTime value, anys VTime width) {
  return NONE
}

func anys VTime memory.call(anys VTime pointer, anys VTime arguments) {
  return NONE
}

# Scope decorators are declared here so include >> raw_memory supplies them.
# The compiler coalesces their scope effects and checks @marked escapes.
decorator marked {
  memory._scope_enter(["marked"])
  run(decor)
  memory._scope_exit()
}

decorator collector {
  memory._scope_enter(["collector"])
  run(decor)
  memory._scope_exit()
}

decorator flee {
  memory._scope_enter(["flee"])
  run(decor)
  memory._scope_exit()
}
