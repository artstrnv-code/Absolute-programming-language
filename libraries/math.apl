func anys VTime math.pi() {
  return 3.141592653589793
}

func anys VTime math.e() {
  return 2.718281828459045
}

func anys VTime math.fcl(anys VTime number) {
  VTime __math_fcl_int = std::int(number)
  if (__math_fcl_int == NONE) {
    return NONE
  }
  if (__math_fcl_int < 0) {
    return NONE
  }
  if (number != __math_fcl_int) {
    return NONE
  }

  VTime __math_fcl_result = 1
  while (__math_fcl_int > 1)(-1) {
    if (__math_fcl_result > 9223372036854775807 / __math_fcl_int) {
      return NONE
    }
    __math_fcl_result *= __math_fcl_int
    __math_fcl_int -= 1
  }
  return __math_fcl_result
}

func anys VTime math.abs(anys VTime value) {
  VTime __math_abs_value = std::float(value)
  if (__math_abs_value < 0.0) {
    return 0.0 - __math_abs_value
  }
  return __math_abs_value
}

func anys VTime math.ln(anys VTime value) {
  VTime __math_ln_value = std::float(value)
  if (__math_ln_value <= 0.0) {
    return NONE
  }

  VTime __math_ln_power = 0.0
  while (__math_ln_value >= 2.0)(2048) {
    __math_ln_value /= 2.0
    __math_ln_power += 1.0
  } limit {
    return NONE
  }
  while (__math_ln_value < 1.0)(2048) {
    __math_ln_value *= 2.0
    __math_ln_power -= 1.0
  } limit {
    return NONE
  }

  VTime __math_ln_y = (__math_ln_value - 1.0) / (__math_ln_value + 1.0)
  VTime __math_ln_y2 = __math_ln_y * __math_ln_y
  VTime __math_ln_term = __math_ln_y
  VTime __math_ln_sum = __math_ln_y
  VTime __math_ln_denominator = 3.0
  VTime __math_ln_index = 0
  while (__math_ln_index < 20)(-1) {
    __math_ln_term *= __math_ln_y2
    __math_ln_sum += __math_ln_term / __math_ln_denominator
    __math_ln_denominator += 2.0
    __math_ln_index += 1
  }
  return 2.0 * __math_ln_sum + __math_ln_power * 0.6931471805599453
}

func anys VTime math.log(anys VTime base, anys VTime number) {
  VTime __math_log_base = std::float(base)
  VTime __math_log_number = std::float(number)
  if (__math_log_base <= 0.0) {
    return NONE
  }
  if (__math_log_base == 1.0) {
    return NONE
  }
  if (__math_log_number <= 0.0) {
    return NONE
  }

  VTime __math_log_base_ln = math::ln(__math_log_base)
  VTime __math_log_number_ln = math::ln(__math_log_number)
  if (__math_log_base_ln == NONE) {
    return NONE
  }
  if (__math_log_number_ln == NONE) {
    return NONE
  }
  return __math_log_number_ln / __math_log_base_ln
}

func anys VTime math.sqrt(anys VTime value) {
  VTime __math_sqrt_value = std::float(value)
  if (__math_sqrt_value < 0.0) {
    return NONE
  }
  if (__math_sqrt_value == 0.0) {
    return 0.0
  }

  VTime __math_sqrt_scale = 1.0
  while (__math_sqrt_value >= 4.0)(1024) {
    __math_sqrt_value /= 4.0
    __math_sqrt_scale *= 2.0
  } limit {
    return NONE
  }
  while (__math_sqrt_value < 1.0)(1024) {
    __math_sqrt_value *= 4.0
    __math_sqrt_scale /= 2.0
  } limit {
    return NONE
  }

  VTime __math_sqrt_result = 1.5
  VTime __math_sqrt_next = 0.0
  VTime __math_sqrt_index = 0
  while (__math_sqrt_index < 64)(-1) {
    __math_sqrt_next = (__math_sqrt_result + __math_sqrt_value / __math_sqrt_result) / 2.0
    if (math::abs(__math_sqrt_next - __math_sqrt_result) < 0.000000000000001 * __math_sqrt_next) {
      return __math_sqrt_next * __math_sqrt_scale
    }
    __math_sqrt_result = __math_sqrt_next
    __math_sqrt_index += 1
  }
  return __math_sqrt_next * __math_sqrt_scale
}

func anys VTime math.cbrt(anys VTime value) {
  VTime __math_cbrt_value = std::float(value)
  VTime __math_cbrt_sign = 1.0
  if (__math_cbrt_value < 0.0) {
    __math_cbrt_sign = 0.0 - 1.0
    __math_cbrt_value = 0.0 - __math_cbrt_value
  }
  if (__math_cbrt_value == 0.0) {
    return 0.0
  }

  VTime __math_cbrt_scale = 1.0
  while (__math_cbrt_value >= 8.0)(1024) {
    __math_cbrt_value /= 8.0
    __math_cbrt_scale *= 2.0
  } limit {
    return NONE
  }
  while (__math_cbrt_value < 1.0)(1024) {
    __math_cbrt_value *= 8.0
    __math_cbrt_scale /= 2.0
  } limit {
    return NONE
  }

  VTime __math_cbrt_result = 2.0
  VTime __math_cbrt_next = 0.0
  VTime __math_cbrt_index = 0
  while (__math_cbrt_index < 64)(-1) {
    __math_cbrt_next = (2.0 * __math_cbrt_result + __math_cbrt_value / (__math_cbrt_result * __math_cbrt_result)) / 3.0
    if (math::abs(__math_cbrt_next - __math_cbrt_result) < 0.000000000000001 * __math_cbrt_next) {
      return __math_cbrt_sign * __math_cbrt_next * __math_cbrt_scale
    }
    __math_cbrt_result = __math_cbrt_next
    __math_cbrt_index += 1
  }
  return __math_cbrt_sign * __math_cbrt_next * __math_cbrt_scale
}

func anys VTime math.rad(anys VTime degrees) {
  return std::float(degrees) * (math::pi() / 180.0)
}

func anys VTime math.deg(anys VTime radians) {
  return std::float(radians) * (180.0 / math::pi())
}

func anys VTime math.sin(anys VTime value) {
  VTime __math_sin_x = std::float(value) % (2.0 * math::pi())
  if (__math_sin_x > math::pi()) {
    __math_sin_x -= 2.0 * math::pi()
  }
  if (__math_sin_x < (0.0 - math::pi())) {
    __math_sin_x += 2.0 * math::pi()
  }

  VTime __math_sin_term = __math_sin_x
  VTime __math_sin_result = __math_sin_x
  VTime __math_sin_x2 = __math_sin_x * __math_sin_x
  VTime __math_sin_index = 1.0
  while (__math_sin_index < 13.0)(-1) {
    VTime __math_sin_denominator = (2.0 * __math_sin_index) * (2.0 * __math_sin_index + 1.0)
    __math_sin_term = (0.0 - __math_sin_term) * __math_sin_x2 / __math_sin_denominator
    __math_sin_result += __math_sin_term
    __math_sin_index += 1.0
  }
  return __math_sin_result
}

func anys VTime math.cos(anys VTime value) {
  VTime __math_cos_x = std::float(value) % (2.0 * math::pi())
  if (__math_cos_x > math::pi()) {
    __math_cos_x -= 2.0 * math::pi()
  }
  if (__math_cos_x < (0.0 - math::pi())) {
    __math_cos_x += 2.0 * math::pi()
  }

  VTime __math_cos_term = 1.0
  VTime __math_cos_result = 1.0
  VTime __math_cos_x2 = __math_cos_x * __math_cos_x
  VTime __math_cos_index = 1.0
  while (__math_cos_index < 13.0)(-1) {
    VTime __math_cos_denominator = (2.0 * __math_cos_index - 1.0) * (2.0 * __math_cos_index)
    __math_cos_term = (0.0 - __math_cos_term) * __math_cos_x2 / __math_cos_denominator
    __math_cos_result += __math_cos_term
    __math_cos_index += 1.0
  }
  return __math_cos_result
}

func anys VTime math.tan(anys VTime value) {
  VTime __math_tan_sin = math::sin(value)
  VTime __math_tan_cos = math::cos(value)
  if (__math_tan_cos == 0.0) {
    return NONE
  }
  return __math_tan_sin / __math_tan_cos
}

func anys VTime math.ctg(anys VTime value) {
  VTime __math_ctg_sin = math::sin(value)
  if (__math_ctg_sin == 0.0) {
    return NONE
  }
  return math::cos(value) / __math_ctg_sin
}

func anys VTime math.atan_series(anys VTime value) {
  VTime __math_atan_series_x2 = value * value
  VTime __math_atan_series_term = value
  VTime __math_atan_series_result = value
  VTime __math_atan_series_divisor = 3.0
  VTime __math_atan_series_index = 0
  while (__math_atan_series_index < 30)(-1) {
    __math_atan_series_term = (0.0 - __math_atan_series_term) * __math_atan_series_x2
    __math_atan_series_result += __math_atan_series_term / __math_atan_series_divisor
    __math_atan_series_divisor += 2.0
    __math_atan_series_index += 1
  }
  return __math_atan_series_result
}

func anys VTime math.atan(anys VTime value) {
  VTime __math_atan_x = std::float(value)
  VTime __math_atan_sign = 1.0
  if (__math_atan_x < 0.0) {
    __math_atan_sign = 0.0 - 1.0
    __math_atan_x = 0.0 - __math_atan_x
  }

  VTime __math_atan_result = 0.0
  if (__math_atan_x > 1.0) {
    __math_atan_result = math::pi() / 2.0 - math::atan_series(1.0 / __math_atan_x)
  } else {
    if (__math_atan_x > 0.41421356237309503) {
      __math_atan_result = math::pi() / 4.0 + math::atan_series((__math_atan_x - 1.0) / (__math_atan_x + 1.0))
    } else {
      __math_atan_result = math::atan_series(__math_atan_x)
    }
  }
  return __math_atan_sign * __math_atan_result
}

func anys VTime math.asin(anys VTime value) {
  VTime __math_asin_x = std::float(value)
  if (__math_asin_x < (0.0 - 1.0)) {
    return NONE
  }
  if (__math_asin_x > 1.0) {
    return NONE
  }
  if (__math_asin_x == 1.0) {
    return math::pi() / 2.0
  }
  if (__math_asin_x == (0.0 - 1.0)) {
    return 0.0 - math::pi() / 2.0
  }
  return math::atan(__math_asin_x / math::sqrt(1.0 - __math_asin_x * __math_asin_x))
}

func anys VTime math.acos(anys VTime value) {
  VTime __math_acos_asin = math::asin(value)
  if (__math_acos_asin == NONE) {
    return NONE
  }
  return math::pi() / 2.0 - __math_acos_asin
}

func anys VTime math.actg(anys VTime value) {
  return math::pi() / 2.0 - math::atan(value)
}

func anys VTime math.modul(anys VTime num, anys VTime t){
  VTime __math_modul_num = std::int(num)
  VTime __math_modul_divisor = std::int(t)
  if ((__math_modul_num == NONE) or (__math_modul_divisor == NONE)) or (__math_modul_divisor == 0) {
    return NONE
  }
  return __math_modul_num % __math_modul_divisor
}

func anys VTime math.S10_at_Sx(anys VTime num, AVInt target) {
  VTime __math_base_value = std::int(num)
  if (((__math_base_value == NONE) or (__math_base_value < 0)) or (target < 2)) or (target > 36) {
    return NONE
  }
  if __math_base_value == 0 {
    return "0"
  }

  VTime __math_base_alphabet = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"
  VTime __math_base_result = ""
  while (__math_base_value > 0) (64) {
    VTime __math_base_digit = math::modul(__math_base_value, target)
    if __math_base_digit == NONE {
      return NONE
    }
    __math_base_result = __math_base_alphabet[__math_base_digit] + __math_base_result
    __math_base_value = std::int(__math_base_value / target)
  } limit {
    return NONE
  }
  return __math_base_result
}
