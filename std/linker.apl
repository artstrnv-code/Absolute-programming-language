# APL bootstrap linker.
# It retains functions reachable from entry code, then resolves their names to
# stable numeric slots before VM execution.

AVStr linker.IMAGE_MAGIC = "APLLOAD2"
AVStr linker.MANIFEST_MAGIC = "APLMAN1"

func anys VTime linker.name_index(anys VTime names, anys VTime name) {
  VTime index = len(names) - 1

  while (index >= 0) (-1) {
    if get(names, index) == name {
      return index
    }

    index -= 1
  }

  return NONE
}

func anys VTime linker.link_exprs(anys VTime expressions, anys VTime function_names) {
  VTime linked = []

  pick(expressions): expression {
    add(linked, linker.link_expr(expression, function_names))
  }

  return linked
}

func anys VTime linker.link_expr(anys VTime expression, anys VTime function_names) {
  VTime opcode = ir.expr_opcode(expression)

  if opcode == ir.EXPR_UNARY {
    return [opcode, get(expression, 1), linker.link_expr(get(expression, 2), function_names)]
  }

  if opcode == ir.EXPR_BINARY {
    return [opcode, get(expression, 1), linker.link_expr(get(expression, 2), function_names), linker.link_expr(get(expression, 3), function_names)]
  }

  if opcode == ir.EXPR_CALL {
    VTime function_index = linker.name_index(function_names, get(expression, 1))
    VTime args = linker.link_exprs(get(expression, 2), function_names)

    if function_index != NONE {
      return [ir.EXPR_CALL_SLOT, function_index, args]
    }

    return [opcode, get(expression, 1), args]
  }

  if opcode == ir.EXPR_CALL_SLOT {
    return [opcode, get(expression, 1), linker.link_exprs(get(expression, 2), function_names)]
  }

  if opcode == ir.EXPR_LIST {
    return [opcode, linker.link_exprs(get(expression, 1), function_names)]
  }

  if opcode == ir.EXPR_INDEX {
    return [opcode, linker.link_expr(get(expression, 1), function_names), linker.link_expr(get(expression, 2), function_names)]
  }

  if opcode == ir.EXPR_SLICE {
    return [opcode, linker.link_expr(get(expression, 1), function_names), linker.link_expr(get(expression, 2), function_names), linker.link_expr(get(expression, 3), function_names), linker.link_expr(get(expression, 4), function_names)]
  }

  if opcode == ir.EXPR_TAG {
    return [opcode, linker.link_expr(get(expression, 1), function_names), get(expression, 2)]
  }

  return expression
}

func anys VTime linker.link_instruction(anys VTime instruction, anys VTime function_names) {
  VTime opcode = ir.opcode(instruction)

  if opcode == ir.OP_DECL {
    return [opcode, get(instruction, 1), get(instruction, 2), linker.link_expr(get(instruction, 3), function_names)]
  }

  if opcode == ir.OP_LIST_DECL {
    return [opcode, get(instruction, 1), linker.link_expr(get(instruction, 2), function_names)]
  }

  if opcode == ir.OP_VTIME_DECL {
    return [opcode, get(instruction, 1), linker.link_expr(get(instruction, 2), function_names)]
  }

  if opcode == ir.OP_ASSIGN {
    return [opcode, get(instruction, 1), get(instruction, 2), linker.link_expr(get(instruction, 3), function_names)]
  }

  if opcode == ir.OP_EXPR {
    return [opcode, linker.link_expr(get(instruction, 1), function_names)]
  }

  if opcode == ir.OP_OUT {
    return [opcode, linker.link_expr(get(instruction, 1), function_names)]
  }

  if opcode == ir.OP_STOP {
    return [opcode, linker.link_expr(get(instruction, 1), function_names)]
  }

  if opcode == ir.OP_FAIL {
    return [opcode, linker.link_expr(get(instruction, 1), function_names)]
  }

  if opcode == ir.OP_ERR_RETURN {
    return [opcode, linker.link_expr(get(instruction, 1), function_names), linker.link_expr(get(instruction, 2), function_names)]
  }

  if opcode == ir.OP_RETURN {
    return [opcode, linker.link_expr(get(instruction, 1), function_names)]
  }

  if opcode == ir.OP_IF {
    return [opcode, linker.link_expr(get(instruction, 1), function_names), linker.link_program(get(instruction, 2), function_names), linker.link_program(get(instruction, 3), function_names)]
  }

  if opcode == ir.OP_WHILE {
    return [opcode, linker.link_expr(get(instruction, 1), function_names), linker.link_expr(get(instruction, 2), function_names), linker.link_program(get(instruction, 3), function_names), linker.link_program(get(instruction, 4), function_names), linker.link_program(get(instruction, 5), function_names)]
  }

  if opcode == ir.OP_MATCH {
    VTime cases = []
    pick(get(instruction, 2)): case_entry {
      VTime patterns = []
      pick(get(case_entry, 0)): pattern {
        VTime linked_pattern = [get(pattern, 0), linker.link_expr(get(pattern, 1), function_names)]
        if get(pattern, 0) == parser.MATCH_RANGE {
          add(linked_pattern, linker.link_expr(get(pattern, 2), function_names))
        }
        add(patterns, linked_pattern)
      }
      add(cases, [patterns, linker.link_program(get(case_entry, 1), function_names)])
    }
    return [opcode, linker.link_expr(get(instruction, 1), function_names), cases, linker.link_program(get(instruction, 3), function_names)]
  }

  if opcode == ir.OP_PICK {
    return [opcode, linker.link_expr(get(instruction, 1), function_names), get(instruction, 2), linker.link_program(get(instruction, 3), function_names)]
  }

  if opcode == ir.OP_FUNC {
    return [opcode, get(instruction, 1), get(instruction, 2), linker.link_program(get(instruction, 3), function_names)]
  }

  if opcode == ir.OP_STATION {
    VTime fields = []
    pick(get(instruction, 2)): field_entry {
      add(fields, [get(field_entry, 0), linker.link_instruction(get(field_entry, 1), function_names)])
    }
    return [opcode, get(instruction, 1), fields, get(instruction, 3)]
  }

  if opcode == ir.OP_THREAD {
    VTime fields = []
    pick(get(instruction, 2)): field {
      add(fields, linker.link_instruction(field, function_names))
    }
    return [opcode, get(instruction, 1), fields, get(instruction, 3), linker.link_program(get(instruction, 4), function_names)]
  }

  if opcode == ir.OP_GO {
    return [opcode, get(instruction, 1), linker.link_expr(get(instruction, 2), function_names)]
  }

  return instruction
}

func anys VTime linker.link_program(anys VTime program, anys VTime function_names) {
  VTime linked = []

  pick(program): instruction {
    add(linked, linker.link_instruction(instruction, function_names))
  }

  return linked
}

func anys VTime linker.collect_exprs_calls(anys VTime expressions, anys VTime function_names, anys VTime reachable) {
  pick(expressions): expression {
    reachable = linker.collect_expr_calls(expression, function_names, reachable)
  }

  return reachable
}

func anys VTime linker.collect_expr_calls(anys VTime expression, anys VTime function_names, anys VTime reachable) {
  VTime opcode = ir.expr_opcode(expression)

  if opcode == ir.EXPR_UNARY {
    return linker.collect_expr_calls(get(expression, 2), function_names, reachable)
  }

  if opcode == ir.EXPR_BINARY {
    reachable = linker.collect_expr_calls(get(expression, 2), function_names, reachable)
    return linker.collect_expr_calls(get(expression, 3), function_names, reachable)
  }

  if opcode == ir.EXPR_CALL {
    VTime name = get(expression, 1)

    # Decorated function targets are passed to the stepper by static name.
    # Keep that function alive even though the generated wrapper does not
    # contain an ordinary call to it.
    if name == "__decorator_begin" {
      VTime args = get(expression, 2)
      if len(args) == 3 {
        VTime target = get(args, 0)
        if ir.expr_opcode(target) == ir.EXPR_LITERAL {
          VTime target_name = ir.expr_value(target)
          if linker.name_index(function_names, target_name) != NONE {
            if linker.name_index(reachable, target_name) == NONE {
              add(reachable, target_name)
            }
          }
        }
      }
    }

    if linker.name_index(function_names, name) != NONE {
      if linker.name_index(reachable, name) == NONE {
        add(reachable, name)
      }
    }

    return linker.collect_exprs_calls(get(expression, 2), function_names, reachable)
  }

  if opcode == ir.EXPR_CALL_SLOT {
    return linker.collect_exprs_calls(get(expression, 2), function_names, reachable)
  }

  if opcode == ir.EXPR_LIST {
    return linker.collect_exprs_calls(get(expression, 1), function_names, reachable)
  }

  if opcode == ir.EXPR_INDEX {
    reachable = linker.collect_expr_calls(get(expression, 1), function_names, reachable)
    return linker.collect_expr_calls(get(expression, 2), function_names, reachable)
  }

  if opcode == ir.EXPR_SLICE {
    reachable = linker.collect_expr_calls(get(expression, 1), function_names, reachable)
    reachable = linker.collect_expr_calls(get(expression, 2), function_names, reachable)
    reachable = linker.collect_expr_calls(get(expression, 3), function_names, reachable)
    return linker.collect_expr_calls(get(expression, 4), function_names, reachable)
  }

  if opcode == ir.EXPR_TAG {
    return linker.collect_expr_calls(get(expression, 1), function_names, reachable)
  }

  return reachable
}

func anys VTime linker.collect_instruction_calls(anys VTime instruction, anys VTime function_names, anys VTime reachable) {
  VTime opcode = ir.opcode(instruction)

  if opcode == ir.OP_DECL {
    return linker.collect_expr_calls(get(instruction, 3), function_names, reachable)
  }

  if opcode == ir.OP_LIST_DECL {
    return linker.collect_expr_calls(get(instruction, 2), function_names, reachable)
  }

  if opcode == ir.OP_VTIME_DECL {
    return linker.collect_expr_calls(get(instruction, 2), function_names, reachable)
  }

  if opcode == ir.OP_ASSIGN {
    return linker.collect_expr_calls(get(instruction, 3), function_names, reachable)
  }

  if opcode == ir.OP_EXPR {
    return linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
  }

  if opcode == ir.OP_OUT {
    return linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
  }

  if opcode == ir.OP_STOP {
    return linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
  }

  if opcode == ir.OP_FAIL {
    return linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
  }

  if opcode == ir.OP_ERR_RETURN {
    reachable = linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
    return linker.collect_expr_calls(get(instruction, 2), function_names, reachable)
  }

  if opcode == ir.OP_RETURN {
    return linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
  }

  if opcode == ir.OP_IF {
    reachable = linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
    reachable = linker.collect_program_calls(get(instruction, 2), function_names, reachable)
    return linker.collect_program_calls(get(instruction, 3), function_names, reachable)
  }

  if opcode == ir.OP_WHILE {
    reachable = linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
    reachable = linker.collect_expr_calls(get(instruction, 2), function_names, reachable)
    reachable = linker.collect_program_calls(get(instruction, 3), function_names, reachable)
    reachable = linker.collect_program_calls(get(instruction, 4), function_names, reachable)
    return linker.collect_program_calls(get(instruction, 5), function_names, reachable)
  }

  if opcode == ir.OP_MATCH {
    reachable = linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
    pick(get(instruction, 2)): case_entry {
      pick(get(case_entry, 0)): pattern {
        reachable = linker.collect_expr_calls(get(pattern, 1), function_names, reachable)
        if get(pattern, 0) == parser.MATCH_RANGE {
          reachable = linker.collect_expr_calls(get(pattern, 2), function_names, reachable)
        }
      }
      reachable = linker.collect_program_calls(get(case_entry, 1), function_names, reachable)
    }
    return linker.collect_program_calls(get(instruction, 3), function_names, reachable)
  }

  if opcode == ir.OP_PICK {
    reachable = linker.collect_expr_calls(get(instruction, 1), function_names, reachable)
    return linker.collect_program_calls(get(instruction, 3), function_names, reachable)
  }

  if opcode == ir.OP_FUNC {
    return linker.collect_program_calls(get(instruction, 3), function_names, reachable)
  }

  if opcode == ir.OP_STATION {
    pick(get(instruction, 2)): field_entry {
      reachable = linker.collect_instruction_calls(get(field_entry, 1), function_names, reachable)
    }
    return reachable
  }

  if opcode == ir.OP_THREAD {
    pick(get(instruction, 2)): field {
      reachable = linker.collect_instruction_calls(field, function_names, reachable)
    }
    return linker.collect_program_calls(get(instruction, 4), function_names, reachable)
  }

  if opcode == ir.OP_GO {
    return linker.collect_expr_calls(get(instruction, 2), function_names, reachable)
  }

  return reachable
}

func anys VTime linker.collect_program_calls(anys VTime program, anys VTime function_names, anys VTime reachable) {
  pick(program): instruction {
    reachable = linker.collect_instruction_calls(instruction, function_names, reachable)
  }

  return reachable
}

func anys VTime linker.reachable_function_names(anys VTime entry, anys VTime functions) {
  VTime function_names = get(functions, 0)
  VTime bodies = get(functions, 2)
  VTime reachable = linker.collect_program_calls(entry, function_names, [])
  VTime index = 0

  while (index < len(reachable)) (-1) {
    VTime function_index = linker.name_index(function_names, get(reachable, index))

    if function_index != NONE {
      reachable = linker.collect_program_calls(get(bodies, function_index), function_names, reachable)
    }

    index += 1
  }

  return reachable
}

func anys VTime linker.retain_functions(anys VTime functions, anys VTime reachable) {
  VTime source_names = get(functions, 0)
  VTime source_params = get(functions, 1)
  VTime source_bodies = get(functions, 2)
  VTime names = []
  VTime params = []
  VTime bodies = []
  VTime index = 0

  while (index < len(source_names)) (-1) {
    if linker.name_index(reachable, get(source_names, index)) != NONE {
      add(names, get(source_names, index))
      add(params, get(source_params, index))
      add(bodies, get(source_bodies, index))
    }

    index += 1
  }

  return [names, params, bodies, get(functions, 3)]
}

func anys VTime linker.link_functions(anys VTime functions) {
  VTime names = get(functions, 0)
  VTime bodies = []

  pick(get(functions, 2)): body {
    add(bodies, linker.link_program(body, names))
  }

  return [names, get(functions, 1), bodies, get(functions, 3)]
}

func anys VTime linker.link_complete_image(anys VTime entry, anys VTime functions) {
  VTime names = get(functions, 0)
  return [linker.IMAGE_MAGIC, linker.link_program(entry, names), linker.link_functions(functions)]
}

func anys VTime linker.link_image(anys VTime entry, anys VTime functions) {
  VTime reachable = linker.reachable_function_names(entry, functions)
  VTime retained = linker.retain_functions(functions, reachable)
  VTime names = get(retained, 0)
  return [linker.IMAGE_MAGIC, linker.link_program(entry, names), linker.link_functions(retained)]
}
