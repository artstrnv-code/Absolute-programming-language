AVInt std::main() {
  dict values {
    AVInt count = 2 => 3
  }
  std::reserve(values, "count", 4)
  out values[count]
  std::lock(values)
  out values[count]
  std::lock(values)
  out values[count]
  std::unlock(values)
  out values[count]
  std::unlock(values)
  out values[count]
  return 0
}
