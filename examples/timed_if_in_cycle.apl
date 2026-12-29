include >> datetime

func anys VTime utc_milliseconds() {
  VTime current = std::now_utc()
  VTime days = datetime::to_day_number(
    std::get(current, 0),
    std::get(current, 1),
    std::get(current, 2)
  )
  return days * 86400000 + std::get(current, 3) * 3600000 + std::get(current, 4) * 60000 + std::get(current, 5) * 1000 + std::get(current, 6)
}

func anys VTime leak_timed(ASVStr bits, AVInt bit_count) {
  AVInt i = 0
  while (i < bit_count)(bit_count) {
    secret::AUTO_VISIBLE_FLAG(bits) {
      TIMED_IF (bits[i] == "0") {
        VISIBLE = false
      } else {
        VISIBLE = true
      }
    }

    out secret::READ_VISIBLE_FLAG(bits)
    i += 1
  }
  return 0
}

func anys VTime leak_control(ASVStr bits, AVInt bit_count) {
  AVInt i = 0
  while (i < bit_count)(bit_count) {
    secret::AUTO_VISIBLE_FLAG(bits) {
      if (bits[i] == "0") {
        VISIBLE = false
      } else {
        VISIBLE = true
      }
    }

    out secret::READ_VISIBLE_FLAG(bits)
    i += 1
  }
  return 0
}

AVInt std::main() {
  ASVStr secret_bits = "10100101010000101011110000101010000001110001010101000"
  AVInt bit_count = 53

  VTime timed_started = utc_milliseconds()
  leak_timed(secret_bits, bit_count)
  VTime timed_elapsed = utc_milliseconds() - timed_started

  out "timed_if: "
  out timed_elapsed
  out " ms\n"

  VTime control_started = utc_milliseconds()
  leak_control(secret_bits, bit_count)
  VTime control_elapsed = utc_milliseconds() - control_started

  out "ordinary_if: "
  out control_elapsed
  out " ms\n"
  return 0
}
