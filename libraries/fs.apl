# Public filesystem facade. Host primitives deliberately return NONE/false for
# ordinary OS failures so callers can choose their own error policy.

func anys VTime fs.read(AVStr path) {
  return host::fs_read(path)
}

func anys VTime fs.read_bytes(AVStr path) {
  return host::fs_read_bytes(path)
}

func anys Bool fs.write(AVStr path, AVStr text) {
  return host::fs_write(path, text)
}

func anys Bool fs.append(AVStr path, AVStr text) {
  return host::fs_append(path, text)
}

func anys Bool fs.write_bytes(AVStr path, AVBytes value) {
  return host::fs_write_bytes(path, value)
}

func anys Bool fs.exists(AVStr path) {
  return host::fs_exists(path)
}

func anys VTime fs.canonicalize(AVStr path) {
  return host::fs_canonicalize(path)
}

func anys Bool fs.mkdir(AVStr path) {
  return host::fs_mkdir(path)
}

func anys Bool fs.copy(AVStr source, AVStr target) {
  return host::fs_copy(source, target)
}

func anys Bool fs.remove(AVStr path) {
  return host::fs_remove(path)
}

func anys VTime fs.list(AVStr path) {
  return host::fs_list(path)
}

func anys Bool fs.is_dir(AVStr path) {
  return host::fs_is_dir(path)
}

func anys VTime fs.size(AVStr path) {
  return host::fs_size(path)
}

func anys Bool fs.rename(AVStr source, AVStr target) {
  return host::fs_rename(source, target)
}

func anys Bool fs.remove_all(AVStr path) {
  return host::fs_remove_all(path)
}
