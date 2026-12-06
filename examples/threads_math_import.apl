include >> math

station depot {
}

thread worker {
  start depot
  out math::sqrt(81)
}
