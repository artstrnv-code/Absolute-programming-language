# Runtime access to source-shaped APL Data files (.apd).
# Compile-time overlays use `data::read` and do not need this library.

func anys VTime data.getline(AVInt index, AVStr path) {
  return host::data_getline(index, path)
}

func AVInt data.count(AVStr path) {
  return host::data_count(path)
}
