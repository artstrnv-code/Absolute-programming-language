# APL runtime prelude.
# These functions are deliberately written in APL so the language can begin
# moving toward self-hosted runtime behavior.

func anys VTime apl.is_none(anys VTime value) {
  return value == NONE
}

func anys VTime apl.not_none(anys VTime value) {
  return value != NONE
}

func anys VTime apl.first(anys VTime value) {
  return get(value, 0)
}

func anys VTime apl.pow_int(anys VTime base, anys VTime exponent) {
  if exponent < 0 {
    return NONE
  }

  VTime result = 1
  VTime index = 0

  while (index < exponent) (-1) {
    result *= base
    index += 1
  }

  return result
}
