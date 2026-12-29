# APL lexer helpers.
# This file is part of the standard prelude and is compiled together with
# user code.

AVStr lexer.TOKEN_KW = "Keyword"
AVStr lexer.TOKEN_IDENT = "Ident"
AVStr lexer.TOKEN_INT = "Int"
AVStr lexer.TOKEN_FLOAT = "Float"
AVStr lexer.TOKEN_STR = "Str"
AVStr lexer.TOKEN_SYM = "Symbol"
AVStr lexer.TOKEN_NEWLINE = "Newline"
AVStr lexer.TOKEN_LIST_NEWLINE = "ListNewline"
AVStr lexer.TOKEN_ERROR = "Error"
AVStr lexer.TOKEN_EOF = "Eof"

List lexer.KEYWORDS = ["include", "exclude", "using", "namespace", "nc", "if", "else", "while", "match", "case", "default", "pick", "break", "continue", "station", "thread", "go",
    "dict", "class", "struct", "override", "func", "decorator", "DLLfunc", "return", "ERR", "true", "false", "and", "or", "not",
    "out", "input", "secret", "secretup", "info", "stop", "fail", "NONE",
    "VTime", "List", "AV", "ASV", "SASV",
    "AVInt", "AVFloat", "AVBool", "AVStr", "AVBytes", "AVJson",
    "ASVInt", "ASVFloat", "ASVBool", "ASVStr", "ASVBytes", "ASVJson",
    "SASVInt", "SASVFloat", "SASVBool", "SASVStr", "SASVBytes", "SASVJson"]

List lexer.DIGITS = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
List lexer.SINGLE_SYMBOLS = ["(", ")", "{", "}", "[", "]", ",", ":", "+", "-", "*", "/", "%", "=", "!", ">", "<", "@", "^", "$"]
List lexer.DOUBLE_SYMBOLS = ["=>", ":=", "==", "!=", ">=", "<=", ">>", "<<", "+=", "-=", "*=", "/=", "%=", "**", "++", "--", ".."]

func anys VTime lexer.is_space(anys VTime value) {
  if value == " " {
    return true
  }

  if ord(value) == 9 {
    return true
  }

  return false
}

func anys VTime lexer.is_line_end(anys VTime value) {
  if ord(value) == 10 {
    return true
  }

  if ord(value) == 13 {
    return true
  }

  return false
}

func anys VTime lexer.is_quote(anys VTime value) {
  return ord(value) == 34
}

# Directional-format characters can make the visible source disagree with its
# actual order (the Trojan Source class of attacks). They are never meaningful
# APL syntax, including inside comments and string literals, so reject them at
# the lexical boundary instead of treating them as identifier text.
func anys VTime lexer.is_forbidden_source_character(anys VTime value) {
  VTime code = ord(value)
  if code == 1564 {
    return true
  }
  if ((code == 8206) or (code == 8207)) {
    return true
  }
  if ((code >= 8234) and (code <= 8238)) {
    return true
  }
  if ((code >= 8294) and (code <= 8297)) {
    return true
  }
  return false
}

func anys VTime lexer.is_single_symbol(anys VTime value) {
  pick(lexer.SINGLE_SYMBOLS): symbol {
    if symbol == value {
      return true
    }
  }

  return false
}

func anys VTime lexer.is_double_symbol(anys VTime value) {
  pick(lexer.DOUBLE_SYMBOLS): symbol {
    if symbol == value {
      return true
    }
  }

  return false
}

func anys VTime lexer.make_token(anys VTime kind, anys VTime value) {
  return [kind, value]
}

func anys VTime lexer.token_value(anys VTime token) {
  return get(token, 1)
}

func anys VTime lexer.token_kind(anys VTime token) {
  return get(token, 0)
}

func anys VTime lexer.position_at(anys VTime source, anys VTime offset) {
  VTime line = 1
  VTime column = 1
  VTime index = 0

  while ((index < offset) and (index < len(source))) (-1) {
    if ord(source[index]) == 13 {
      if (index + 1 < offset) and (ord(source[index + 1]) == 10) {
        index += 1
      }
      line += 1
      column = 1
    } else if ord(source[index]) == 10 {
      line += 1
      column = 1
    } else {
      column += 1
    }

    index += 1
  }

  return [line, column]
}

func anys VTime lexer.is_keyword(anys VTime value) {
  pick(lexer.KEYWORDS): keyword {
    if keyword == value {
      return true
    }
  }

  return false
}

func anys VTime lexer.is_digit(anys VTime value) {
  pick(lexer.DIGITS): digit {
    if digit == value {
      return true
    }
  }

  return false
}

func anys VTime lexer.is_int(anys VTime value) {
  if value == "" {
    return false
  }

  pick(value): ch {
    if lexer.is_digit(ch) == false {
      return false
    }
  }

  return true
}

func anys VTime lexer.is_float(anys VTime value) {
  VTime dot_count = 0
  VTime digit_count = 0
  VTime index = 0

  if value == "" {
    return false
  }

  pick(value): ch {
    if ch == "." {
      if index == 0 {
        return false
      }

      if index == len(value) - 1 {
        return false
      }

      dot_count += 1
    } else {
      if lexer.is_digit(ch) == false {
        return false
      }

      digit_count += 1
    }

    index += 1
  }

  if dot_count != 1 {
    return false
  }

  if digit_count == len(value) - 1 {
    return true
  }

  return false
}

func anys VTime lexer.token_type(anys VTime value) {
  if lexer.is_keyword(value) {
    return lexer.TOKEN_KW
  }

  if lexer.is_float(value) {
    return lexer.TOKEN_FLOAT
  }

  if lexer.is_int(value) {
    return lexer.TOKEN_INT
  }

  return lexer.TOKEN_IDENT
}

func anys VTime lexer.tokenize_core(anys VTime source, anys VTime include_offsets) {
  VTime tokens = []
  VTime offsets = []
  VTime chars = []
  VTime index = 0
  VTime chars_index = 0
  VTime delimiters = []

  while (index < len(source)) (-1) {
    VTime ch = source[index]

    if lexer.is_forbidden_source_character(ch) {
      add(tokens, lexer.make_token(lexer.TOKEN_ERROR, "unexpected character: bidirectional control"))
      if include_offsets {
        add(offsets, index)
      }
      return [tokens, offsets]
    }

    if ch == "#" {
      if len(chars) > 0 {
        VTime text = join(chars, "")
        add(tokens, lexer.make_token(lexer.token_type(text), text))
        if include_offsets {
          add(offsets, chars_index)
        }
        chars = []
      }

      while ((index < len(source)) and (lexer.is_line_end(source[index]) == false)) (-1) {
        if lexer.is_forbidden_source_character(source[index]) {
          add(tokens, lexer.make_token(lexer.TOKEN_ERROR, "unexpected character: bidirectional control"))
          if include_offsets {
            add(offsets, index)
          }
          return [tokens, offsets]
        }
        index += 1
      }

      continue
    }

    if lexer.is_line_end(ch) {
      if len(chars) > 0 {
        VTime text = join(chars, "")
        add(tokens, lexer.make_token(lexer.token_type(text), text))
        if include_offsets {
          add(offsets, chars_index)
        }
        chars = []
      }

      index += 1
      if (ord(ch) == 13) and (index < len(source)) {
        if ord(source[index]) == 10 {
          index += 1
        }
      }

      if len(delimiters) == 0 {
        VTime add_newline = true
        if len(tokens) > 0 {
          if lexer.token_kind(get(tokens, len(tokens) - 1)) == lexer.TOKEN_NEWLINE {
            add_newline = false
          }
        }
        if add_newline {
          add(tokens, lexer.make_token(lexer.TOKEN_NEWLINE, "\n"))
          if include_offsets {
            add(offsets, index)
          }
        }
      } else if get(delimiters, len(delimiters) - 1) {
        if lexer.token_kind(get(tokens, len(tokens) - 1)) != lexer.TOKEN_LIST_NEWLINE {
          add(tokens, lexer.make_token(lexer.TOKEN_LIST_NEWLINE, "\n"))
          if include_offsets {
            add(offsets, index)
          }
        }
      }

      continue
    }

    if lexer.is_space(ch) {
      if len(chars) > 0 {
        VTime text = join(chars, "")
        add(tokens, lexer.make_token(lexer.token_type(text), text))
        if include_offsets {
          add(offsets, chars_index)
        }
        chars = []
      }

      index += 1
      continue
    }

    if lexer.is_quote(ch) {
      if len(chars) > 0 {
        VTime text = join(chars, "")
        add(tokens, lexer.make_token(lexer.token_type(text), text))
        if include_offsets {
          add(offsets, chars_index)
        }
        chars = []
      }

      VTime string_index = index
      index += 1
      VTime text_chars = []

      while ((index < len(source)) and (lexer.is_quote(source[index]) == false)) (-1) {
        if lexer.is_forbidden_source_character(source[index]) {
          add(tokens, lexer.make_token(lexer.TOKEN_ERROR, "unexpected character: bidirectional control"))
          if include_offsets {
            add(offsets, index)
          }
          return [tokens, offsets]
        }
        if source[index] == char(92) {
          VTime escape_index = index
          index += 1

          if index >= len(source) {
            add(tokens, lexer.make_token(lexer.TOKEN_ERROR, "unterminated escape sequence"))
            if include_offsets {
              add(offsets, escape_index)
            }
            return [tokens, offsets]
          }

          VTime escape = source[index]

          if escape == "n" {
            add(text_chars, char(10))
          } else if escape == "r" {
            add(text_chars, char(13))
          } else if escape == "t" {
            add(text_chars, char(9))
          } else if escape == "0" {
            add(text_chars, char(0))
          } else if escape == char(92) {
            add(text_chars, char(92))
          } else if lexer.is_quote(escape) {
            add(text_chars, char(34))
          } else {
            VTime message = join(["invalid escape sequence `", char(92), escape, "`"], "")
            add(tokens, lexer.make_token(lexer.TOKEN_ERROR, message))
            if include_offsets {
              add(offsets, escape_index)
            }
            return [tokens, offsets]
          }
        } else {
          add(text_chars, source[index])
        }

        index += 1
      }

      if index >= len(source) {
        add(tokens, lexer.make_token(lexer.TOKEN_ERROR, "unterminated string literal"))
        if include_offsets {
          add(offsets, string_index)
        }
        return [tokens, offsets]
      }

      VTime text = join(text_chars, "")
      add(tokens, lexer.make_token(lexer.TOKEN_STR, text))
      if include_offsets {
        add(offsets, string_index)
      }

      index += 1

      continue
    }

    if source[index:index + 6] == "=self=" {
      if len(chars) > 0 {
        VTime text = join(chars, "")
        add(tokens, lexer.make_token(lexer.token_type(text), text))
        if include_offsets {
          add(offsets, chars_index)
        }
        chars = []
      }

      add(tokens, lexer.make_token(lexer.TOKEN_SYM, "=self="))
      if include_offsets {
        add(offsets, index)
      }
      index += 6
      continue
    }

    if lexer.is_double_symbol(source[index:index + 2]) {
      if len(chars) > 0 {
        VTime text = join(chars, "")
        add(tokens, lexer.make_token(lexer.token_type(text), text))
        if include_offsets {
          add(offsets, chars_index)
        }
        chars = []
      }

      VTime symbol = source[index:index + 2]
      add(tokens, lexer.make_token(lexer.TOKEN_SYM, symbol))
      if include_offsets {
        add(offsets, index)
      }
      index += 2
      continue
    }

    if lexer.is_single_symbol(ch) {
      if len(chars) > 0 {
        VTime text = join(chars, "")
        add(tokens, lexer.make_token(lexer.token_type(text), text))
        if include_offsets {
          add(offsets, chars_index)
        }
        chars = []
      }

      VTime list_literal = false
      if ch == "[" {
        VTime previous = get(tokens, len(tokens) - 1)
        VTime previous_kind = lexer.token_kind(previous)
        VTime previous_value = lexer.token_value(previous)
        list_literal = ((previous_kind != lexer.TOKEN_IDENT) and (previous_kind != lexer.TOKEN_STR)) and ((previous_value != ")") and (previous_value != "]"))
        if lexer.token_value(get(tokens, len(tokens) - 2)) == "List" {
          list_literal = true
        }
      }
      add(tokens, lexer.make_token(lexer.TOKEN_SYM, ch))
      if include_offsets {
        add(offsets, index)
      }

      if (ch == "(") or (ch == "[") {
        add(delimiters, list_literal)
      } else if (ch == ")") or (ch == "]") {
        if len(delimiters) > 0 {
          VTime ignored = pop(delimiters)
        }
      }
      index += 1
      continue
    } else {
      if len(chars) == 0 {
        chars_index = index
      }

      add(chars, ch)
    }

    index += 1
  }

  if len(chars) > 0 {
    VTime text = join(chars, "")
    add(tokens, lexer.make_token(lexer.token_type(text), text))
    if include_offsets {
      add(offsets, chars_index)
    }
  }

  return [tokens, offsets]
}

func anys VTime lexer.tokenize_with_offsets(anys VTime source) {
  return lexer.tokenize_core(source, true)
}

func anys VTime lexer.tokenize(anys VTime source) {
  return get(lexer.tokenize_core(source, false), 0)
}
