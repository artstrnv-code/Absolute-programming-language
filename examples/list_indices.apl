using namespace std

AVInt main() {
  List matrix [
    [1, 2, 3]
    [4, 5, 6]
  ]
  List values = [10, NONE, 30]
  out matrix[^1][0]
  out ":"
  out values[-1]
  out ":"
  out get(values, ^1)
  out ":"
  out get(values, 1, 99)
  out ":"
  out get(values, 100, 99)
  out ":"
  out values[^2:]
  out ":"
  set(values, ^1, 40)
  out del(values, 0)
  out ":"
  out values
  out "\n"
  return 0
}
