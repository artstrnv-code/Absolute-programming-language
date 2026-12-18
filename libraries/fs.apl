# Public filesystem facade. Host primitives deliberately return NONE/false for
# ordinary OS failures so callers can choose their own error policy.

func anys VTime fs.read(AVStr path) {
  return std::fs_read(path)
}

func anys VTime fs.read_bytes(AVStr path) {
  return std::fs_read_bytes(path)
}

func anys Bool fs.write(AVStr path, AVStr text) {
  return std::fs_write(path, text)
}

func anys Bool fs.append(AVStr path, AVStr text) {
  return std::fs_append(path, text)
}

func anys Bool fs.write_bytes(AVStr path, AVBytes value) {
  return std::fs_write_bytes(path, value)
}

func anys Bool fs.exists(AVStr path) {
  return std::fs_exists(path)
}

func anys Bool fs.mkdir(AVStr path) {
  return std::fs_mkdir(path)
}

func anys Bool fs.copy(AVStr source, AVStr target) {
  return std::fs_copy(source, target)
}

func anys Bool fs.remove(AVStr path) {
  return std::fs_remove(path)
}
