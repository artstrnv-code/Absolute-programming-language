include >> threads

station depot {
}

thread worker {
  start "depot"
  out "threads contract loaded\n"
}
