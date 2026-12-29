func anys VTime timer.start_timer() {
  return host::timer_start()
}

func anys VTime timer.stop_timer() {
  return host::timer_stop()
}

func anys VTime timer.return_timer(anys VTime unit) {
  VTime __timer_elapsed = host::timer_elapsed()
  if unit == "ms" {
    return __timer_elapsed * 1000.0
  }
  if unit == "s" {
    return __timer_elapsed
  }
  if unit == "m" {
    return __timer_elapsed / 60.0
  }
  return NONE
}
