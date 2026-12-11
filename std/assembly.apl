# APL-owned textual x86-64 assembly emitter.
# It consumes verified APLABI1 and calls a small native runtime ABI.

AVStr assembly.MAGIC = "APLASM1"
AVStr assembly.ENTRY_SYMBOL = "apl_program_entry"
AVInt assembly.RUNTIME_ABI_VERSION = 2

AVInt assembly.ARG_IMMEDIATE = 0
AVInt assembly.ARG_POINTER = 1
AVInt assembly.ARG_NULL = 2

func anys VTime assembly.arg_immediate(anys VTime value) {
  return [assembly.ARG_IMMEDIATE, value]
}

func anys VTime assembly.arg_pointer(anys VTime label) {
  return [assembly.ARG_POINTER, label]
}

func anys VTime assembly.arg_null() {
  return [assembly.ARG_NULL, 0]
}

func anys VTime assembly.state(anys VTime code, anys VTime tables) {
  return [code, tables]
}

func anys VTime assembly.emit(anys VTime state, anys VTime text) {
  VTime code = get(state, 0)
  add(code, text)
  return assembly.state(code, get(state, 1))
}

func anys VTime assembly.emit_table(anys VTime state, anys VTime text) {
  VTime tables = get(state, 1)
  add(tables, text)
  return assembly.state(get(state, 0), tables)
}

func anys VTime assembly.is_windows(anys VTime target) {
  return get(target, 0) == 0
}

func anys VTime assembly.argument_register(anys VTime target, anys VTime index) {
  return get(get(target, 8), index)
}

func anys VTime assembly.pool_label(anys VTime ref) {
  return join([".Lapl_pool_", str(ref)], "")
}

func anys VTime assembly.block_label(anys VTime tag, anys VTime label) {
  return join([".Lapl_block_", tag, "_", str(label)], "")
}

func anys VTime assembly.function_symbol(anys VTime slot) {
  return join(["apl_fn_", str(slot)], "")
}

func anys VTime assembly.function_epilogue(anys VTime slot) {
  return join([".Lapl_epilogue_fn_", str(slot)], "")
}

func anys VTime assembly.target_table_label(anys VTime tag, anys VTime index) {
  return join([".Lapl_targets_", tag, "_", str(index)], "")
}

func anys VTime assembly.param_table_label(anys VTime slot) {
  return join([".Lapl_params_", str(slot)], "")
}

func anys VTime assembly.render_arg(anys VTime target, anys VTime index, anys VTime arg) {
  VTime register = assembly.argument_register(target, index)
  VTime kind = get(arg, 0)

  if kind == assembly.ARG_IMMEDIATE {
    return join(["  mov ", register, ", ", str(get(arg, 1)), "\n"], "")
  }

  if kind == assembly.ARG_POINTER {
    return join(["  lea ", register, ", [rip + ", get(arg, 1), "]\n"], "")
  }

  return join(["  xor ", register, ", ", register, "\n"], "")
}

func anys VTime assembly.call_prefix(anys VTime target, anys VTime symbol, anys VTime args) {
  VTime parts = [join(["  mov ", assembly.argument_register(target, 0), ", r12\n"], "")]
  VTime index = 0

  pick(args): arg {
    add(parts, assembly.render_arg(target, index + 1, arg))
    index += 1
  }

  add(parts, join(["  call ", symbol, "\n"], ""))
  return join(parts, "")
}

func anys VTime assembly.checked_call(anys VTime target, anys VTime symbol, anys VTime args, anys VTime epilogue) {
  return join([
    assembly.call_prefix(target, symbol, args),
    "  test eax, eax\n",
    "  jne ", epilogue, "\n"
  ], "")
}

func anys VTime assembly.branch_call(anys VTime target, anys VTime symbol, anys VTime args, anys VTime branch_label, anys VTime epilogue) {
  return join([
    assembly.call_prefix(target, symbol, args),
    "  test eax, eax\n",
    "  js ", epilogue, "\n",
    "  jne ", branch_label, "\n"
  ], "")
}

func anys VTime assembly.prologue(anys VTime target, anys VTime symbol, anys VTime public_symbol) {
  VTime parts = []

  if public_symbol {
    add(parts, join([".globl ", symbol, "\n"], ""))

    if assembly.is_windows(target) {
      add(parts, join([".def ", symbol, "; .scl 2; .type 32; .endef\n"], ""))
    }
  }

  if assembly.is_windows(target) != true {
    add(parts, join([".type ", symbol, ", @function\n"], ""))
  }

  add(parts, ".p2align 4\n")
  add(parts, join([symbol, ":\n"], ""))
  add(parts, "  push rbp\n")
  add(parts, "  mov rbp, rsp\n")
  add(parts, "  push r12\n")

  if assembly.is_windows(target) {
    add(parts, "  sub rsp, 40\n")
  } else {
    add(parts, "  sub rsp, 8\n")
  }

  add(parts, join(["  mov r12, ", assembly.argument_register(target, 0), "\n"], ""))
  return join(parts, "")
}

func anys VTime assembly.epilogue(anys VTime target) {
  if assembly.is_windows(target) {
    return "  add rsp, 40\n  pop r12\n  pop rbp\n  ret\n"
  }

  return "  add rsp, 8\n  pop r12\n  pop rbp\n  ret\n"
}

func anys VTime assembly.utf8_bytes(anys VTime text) {
  VTime encoded = []

  pick(text): ch {
    VTime code = ord(ch)

    if code <= 127 {
      add(encoded, code)
    } else if code <= 2047 {
      VTime high = int(code / 64)
      add(encoded, 192 + high)
      add(encoded, 128 + code - high * 64)
    } else if code <= 65535 {
      VTime high = int(code / 4096)
      VTime middle = int(code / 64) - high * 64
      add(encoded, 224 + high)
      add(encoded, 128 + middle)
      add(encoded, 128 + code - int(code / 64) * 64)
    } else {
      VTime high = int(code / 262144)
      VTime next = int(code / 4096) - high * 64
      VTime middle = int(code / 64) - int(code / 4096) * 64
      add(encoded, 240 + high)
      add(encoded, 128 + next)
      add(encoded, 128 + middle)
      add(encoded, 128 + code - int(code / 64) * 64)
    }
  }

  return encoded
}

func anys VTime assembly.byte_line(anys VTime encoded) {
  if len(encoded) == 0 {
    return ""
  }

  VTime values = []

  pick(encoded): byte {
    add(values, str(byte))
  }

  return join(["  .byte ", join(values, ", "), "\n"], "")
}

func anys VTime assembly.pool_record(anys VTime entry, anys VTime index) {
  VTime kind = get(entry, 0)
  VTime value = get(entry, 1)
  VTime parts = [assembly.pool_label(index), ":\n", "  .quad ", str(kind), "\n"]

  if (kind == abi.POOL_NAME) or (kind == abi.POOL_STR) {
    VTime encoded = assembly.utf8_bytes(value)
    add(parts, join(["  .quad ", str(len(encoded)), "\n"], ""))
    add(parts, assembly.byte_line(encoded))
  } else {
    add(parts, "  .quad 8\n")

    if kind == abi.POOL_FLOAT {
      add(parts, join(["  .double ", str(value), "\n"], ""))
    } else if kind == abi.POOL_BOOL {
      if value {
        add(parts, "  .quad 1\n")
      } else {
        add(parts, "  .quad 0\n")
      }
    } else {
      add(parts, join(["  .quad ", str(value), "\n"], ""))
    }
  }

  add(parts, "  .balign 8\n")
  return join(parts, "")
}

func anys VTime assembly.ref_table(anys VTime label, anys VTime refs) {
  VTime parts = [label, ":\n"]

  if len(refs) == 0 {
    add(parts, "  .quad 0\n")
  } else {
    pick(refs): ref {
      if ref < 0 {
        add(parts, "  .quad 0\n")
      } else {
        add(parts, join(["  .quad ", assembly.pool_label(ref), "\n"], ""))
      }
    }
  }

  return join(parts, "")
}

func anys VTime assembly.emit_checked(anys VTime state, anys VTime target, anys VTime symbol, anys VTime args, anys VTime epilogue) {
  return assembly.emit(state, assembly.checked_call(target, symbol, args, epilogue))
}

func anys VTime assembly.builtin_symbol(anys VTime builtin_id) {
  return join(["apl_rt_builtin_", get(abi.BUILTINS, builtin_id)], "")
}

func anys VTime assembly.emit_instruction(anys VTime instruction, anys VTime index, anys VTime tag, anys VTime target, anys VTime epilogue, anys VTime state) {
  VTime opcode = get(instruction, 0)

  if opcode == abi.OP_CONST {
    return assembly.emit_checked(state, target, "apl_rt_push_const", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1)))], epilogue)
  }

  if opcode == abi.OP_NONE {
    return assembly.emit_checked(state, target, "apl_rt_push_none", [], epilogue)
  }

  if opcode == abi.OP_INPUT {
    return assembly.emit_checked(state, target, "apl_rt_input", [], epilogue)
  }

  if opcode == abi.OP_NAMED_INPUT {
    return assembly.emit_checked(state, target, "apl_rt_named_input", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1)))], epilogue)
  }

  if opcode == abi.OP_SECRET_INPUT {
    return assembly.emit_checked(state, target, "apl_rt_secret_input", [], epilogue)
  }

  if opcode == abi.OP_LOAD {
    return assembly.emit_checked(state, target, "apl_rt_load", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1)))], epilogue)
  }

  if opcode == abi.OP_UNARY {
    return assembly.emit_checked(state, target, "apl_rt_unary", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  if opcode == abi.OP_BINARY {
    return assembly.emit_checked(state, target, "apl_rt_binary", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  if opcode == abi.OP_CALL_BUILTIN {
    VTime table_label = assembly.target_table_label(tag, index)
    state = assembly.emit_table(state, assembly.ref_table(table_label, get(instruction, 3)))
    if (get(abi.BUILTINS, get(instruction, 1)) == "get") and (get(instruction, 2) == 3) {
      return assembly.emit_checked(state, target, "apl_rt_builtin_get_default", [assembly.arg_pointer(table_label)], epilogue)
    }
    return assembly.emit_checked(state, target, assembly.builtin_symbol(get(instruction, 1)), [assembly.arg_pointer(table_label)], epilogue)
  }

  if opcode == abi.OP_CALL_SLOT {
    return assembly.emit_checked(state, target, assembly.function_symbol(get(instruction, 1)), [], epilogue)
  }

  if opcode == abi.OP_LIST {
    return assembly.emit_checked(state, target, "apl_rt_list", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  if opcode == abi.OP_INDEX {
    return assembly.emit_checked(state, target, "apl_rt_index", [], epilogue)
  }

  if opcode == abi.OP_SLICE {
    return assembly.emit_checked(state, target, "apl_rt_slice", [], epilogue)
  }

  if opcode == abi.OP_SELF {
    return assembly.emit_checked(state, target, "apl_rt_self", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1)))], epilogue)
  }

  if opcode == abi.OP_TAG {
    return assembly.emit_checked(state, target, "apl_rt_tag", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  if opcode == abi.OP_DECLARE {
    return assembly.emit_checked(state, target, "apl_rt_declare", [assembly.arg_immediate(get(instruction, 1)), assembly.arg_pointer(assembly.pool_label(get(instruction, 2)))], epilogue)
  }

  if opcode == abi.OP_DECLARE_LIST {
    return assembly.emit_checked(state, target, "apl_rt_declare_list", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1)))], epilogue)
  }

  if opcode == abi.OP_DECLARE_VTIME {
    return assembly.emit_checked(state, target, "apl_rt_declare_vtime", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1)))], epilogue)
  }

  if opcode == abi.OP_ASSIGN {
    return assembly.emit_checked(state, target, "apl_rt_assign", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1))), assembly.arg_immediate(get(instruction, 2))], epilogue)
  }

  if opcode == abi.OP_INFO_ASSIGN {
    return assembly.emit_checked(state, target, "apl_rt_info_assign", [
      assembly.arg_pointer(assembly.pool_label(get(instruction, 1))),
      assembly.arg_pointer(assembly.pool_label(get(instruction, 2))),
      assembly.arg_pointer(assembly.pool_label(get(instruction, 3)))
    ], epilogue)
  }

  if opcode == abi.OP_DROP {
    return assembly.emit_checked(state, target, "apl_rt_drop", [], epilogue)
  }

  if opcode == abi.OP_SECRETUP {
    return assembly.emit_checked(state, target, "apl_rt_secretup", [assembly.arg_pointer(assembly.pool_label(get(instruction, 1)))], epilogue)
  }

  if opcode == abi.OP_OUT {
    return assembly.emit_checked(state, target, "apl_rt_out", [], epilogue)
  }

  if opcode == abi.OP_STOP {
    state = assembly.emit(state, assembly.call_prefix(target, "apl_rt_stop", []))
    return assembly.emit(state, join(["  jmp ", epilogue, "\n"], ""))
  }

  if opcode == abi.OP_FAIL {
    state = assembly.emit(state, assembly.call_prefix(target, "apl_rt_fail", []))
    return assembly.emit(state, join(["  jmp ", epilogue, "\n"], ""))
  }

  if opcode == abi.OP_ERR_RETURN {
    state = assembly.emit(state, assembly.call_prefix(target, "apl_rt_error_return", []))
    return assembly.emit(state, join(["  jmp ", epilogue, "\n"], ""))
  }

  if opcode == abi.OP_RETURN {
    state = assembly.emit(state, assembly.call_prefix(target, "apl_rt_return", [assembly.arg_immediate(get(instruction, 1))]))
    return assembly.emit(state, join(["  jmp ", epilogue, "\n"], ""))
  }

  if opcode == abi.OP_LABEL {
    return assembly.emit(state, join([assembly.block_label(tag, get(instruction, 1)), ":\n"], ""))
  }

  if opcode == abi.OP_JUMP {
    return assembly.emit(state, join(["  jmp ", assembly.block_label(tag, get(instruction, 1)), "\n"], ""))
  }

  if opcode == abi.OP_JUMP_IF_FALSE {
    return assembly.emit(state, assembly.branch_call(target, "apl_rt_branch_false", [], assembly.block_label(tag, get(instruction, 1)), epilogue))
  }

  if opcode == abi.OP_SCOPE_ENTER {
    return assembly.emit_checked(state, target, "apl_rt_scope_enter", [], epilogue)
  }

  if opcode == abi.OP_SCOPE_EXIT {
    return assembly.emit_checked(state, target, "apl_rt_scope_exit", [], epilogue)
  }

  if opcode == abi.OP_UNWIND_JUMP {
    state = assembly.emit_checked(state, target, "apl_rt_unwind", [assembly.arg_immediate(get(instruction, 1))], epilogue)
    return assembly.emit(state, join(["  jmp ", assembly.block_label(tag, get(instruction, 2)), "\n"], ""))
  }

  if opcode == abi.OP_LOOP_ENTER {
    return assembly.emit_checked(state, target, "apl_rt_loop_enter_dynamic", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  if opcode == abi.OP_LOOP_CHECK {
    return assembly.emit(state, assembly.branch_call(target, "apl_rt_loop_check", [assembly.arg_immediate(get(instruction, 1))], assembly.block_label(tag, get(instruction, 2)), epilogue))
  }

  if opcode == abi.OP_LOOP_EXIT {
    return assembly.emit_checked(state, target, "apl_rt_loop_exit", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  if opcode == abi.OP_PICK_ENTER {
    return assembly.emit_checked(state, target, "apl_rt_pick_enter", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  if opcode == abi.OP_PICK_NEXT {
    return assembly.emit(state, assembly.branch_call(target, "apl_rt_pick_next", [assembly.arg_immediate(get(instruction, 1)), assembly.arg_pointer(assembly.pool_label(get(instruction, 2)))], assembly.block_label(tag, get(instruction, 3)), epilogue))
  }

  if opcode == abi.OP_PICK_EXIT {
    return assembly.emit_checked(state, target, "apl_rt_pick_exit", [assembly.arg_immediate(get(instruction, 1))], epilogue)
  }

  return state
}

func anys VTime assembly.emit_public_int_literal_update(anys VTime state, anys VTime instruction, anys VTime assignment, anys VTime index, anys VTime tag, anys VTime target, anys VTime epilogue) {
  VTime name = assembly.pool_label(get(assignment, 1))
  VTime literal = assembly.pool_label(get(instruction, 1))
  VTime slow = join([".Lapl_int_slow_", tag, "_", str(index)], "")
  VTime done = join([".Lapl_int_done_", tag, "_", str(index)], "")
  VTime operation = "add"
  if get(assignment, 2) == 2 {
    operation = "sub"
  }
  state = assembly.emit(state, join([
    "  mov ", assembly.argument_register(target, 0), ", r12\n",
    "  lea ", assembly.argument_register(target, 1), ", [rip + ", name, "]\n",
    "  lea ", assembly.argument_register(target, 2), ", [rip + ", literal, "]\n",
    "  call apl_rt_public_int_literal_slot\n",
    "  test rax, rax\n",
    "  je ", slow, "\n",
    "  mov r10, qword ptr [rax]\n",
    "  mov r11, qword ptr [rip + ", literal, " + 16]\n",
    "  ", operation, " r10, r11\n",
    "  jo ", slow, "\n",
    "  mov qword ptr [rax], r10\n",
    "  jmp ", done, "\n",
    slow, ":\n"
  ], ""))
  state = assembly.emit_checked(state, target, "apl_rt_push_const", [assembly.arg_pointer(literal)], epilogue)
  state = assembly.emit_checked(state, target, "apl_rt_assign", [assembly.arg_pointer(name), assembly.arg_immediate(get(assignment, 2))], epilogue)
  return assembly.emit(state, join([done, ":\n"], ""))
}

func anys VTime assembly.emit_public_int_compare_branch(anys VTime state, anys VTime left, anys VTime right, anys VTime binary, anys VTime branch, anys VTime index, anys VTime tag, anys VTime target, anys VTime epilogue) {
  VTime left_name = assembly.pool_label(get(left, 1))
  VTime right_name = assembly.pool_label(get(right, 1))
  VTime branch_label = assembly.block_label(tag, get(branch, 1))
  VTime slow = join([".Lapl_cmp_slow_", tag, "_", str(index)], "")
  VTime done = join([".Lapl_cmp_done_", tag, "_", str(index)], "")
  state = assembly.emit(state, join([
    assembly.call_prefix(target, "apl_rt_public_int_compare_names", [
      assembly.arg_pointer(left_name),
      assembly.arg_pointer(right_name),
      assembly.arg_immediate(get(binary, 1))
    ]),
    "  test eax, eax\n",
    "  js ", slow, "\n",
    "  jne ", branch_label, "\n",
    "  jmp ", done, "\n",
    slow, ":\n"
  ], ""))
  state = assembly.emit_checked(state, target, "apl_rt_load", [assembly.arg_pointer(left_name)], epilogue)
  state = assembly.emit_checked(state, target, "apl_rt_load", [assembly.arg_pointer(right_name)], epilogue)
  state = assembly.emit_checked(state, target, "apl_rt_binary", [assembly.arg_immediate(get(binary, 1))], epilogue)
  state = assembly.emit(state, assembly.branch_call(target, "apl_rt_branch_false", [], branch_label, epilogue))
  return assembly.emit(state, join([done, ":\n"], ""))
}

# Recognize only a generated while with one integer update and empty limit/else
# blocks. The original instructions remain immediately after the fast probe.
func anys VTime assembly.simple_int_loop_shape(anys VTime code, anys VTime index, anys VTime public_int_names) {
  if index + 30 >= len(code) {
    return NONE
  }
  VTime expected = [
    abi.OP_CONST, abi.OP_LOOP_ENTER, abi.OP_LOAD, abi.OP_LOAD, abi.OP_BINARY,
    abi.OP_JUMP_IF_FALSE, abi.OP_LABEL, abi.OP_LOOP_CHECK, abi.OP_SCOPE_ENTER,
    abi.OP_CONST, abi.OP_ASSIGN, abi.OP_SCOPE_EXIT, abi.OP_LABEL,
    abi.OP_LOAD, abi.OP_LOAD, abi.OP_BINARY, abi.OP_JUMP_IF_FALSE, abi.OP_JUMP,
    abi.OP_LABEL, abi.OP_LOOP_EXIT, abi.OP_SCOPE_ENTER, abi.OP_SCOPE_EXIT,
    abi.OP_JUMP, abi.OP_LABEL, abi.OP_LOOP_EXIT, abi.OP_SCOPE_ENTER,
    abi.OP_SCOPE_EXIT, abi.OP_JUMP, abi.OP_LABEL, abi.OP_LOOP_EXIT,
    abi.OP_LABEL
  ]
  VTime offset = 0
  pick(expected): opcode {
    if get(get(code, index + offset), 0) != opcode {
      return NONE
    }
    offset += 1
  }
  VTime counter = get(get(code, index + 2), 1)
  VTime bound = get(get(code, index + 3), 1)
  VTime comparison = get(get(code, index + 4), 1)
  VTime assignment = get(get(code, index + 10), 2)
  VTime loop_id = get(get(code, index + 1), 1)
  VTime check_label = get(get(code, index + 6), 1)
  VTime limit_label = get(get(code, index + 18), 1)
  VTime else_label = get(get(code, index + 23), 1)
  VTime normal_label = get(get(code, index + 28), 1)
  VTime end_label = get(get(code, index + 30), 1)
  if (counter == bound) or (comparison > 5) {
    return NONE
  }
  if (assignment != 1) and (assignment != 2) {
    return NONE
  }
  if (parser.includes_value(public_int_names, counter) != true) or (parser.includes_value(public_int_names, bound) != true) {
    return NONE
  }
  if (get(get(code, index + 10), 1) != counter) or (get(get(code, index + 13), 1) != counter) {
    return NONE
  }
  if (get(get(code, index + 14), 1) != bound) or (get(get(code, index + 15), 1) != comparison) {
    return NONE
  }
  if (get(get(code, index + 7), 1) != loop_id) or (get(get(code, index + 19), 1) != loop_id) {
    return NONE
  }
  if (get(get(code, index + 24), 1) != loop_id) or (get(get(code, index + 29), 1) != loop_id) {
    return NONE
  }
  if (get(get(code, index + 7), 2) != limit_label) or (get(get(code, index + 17), 1) != check_label) {
    return NONE
  }
  if (get(get(code, index + 5), 1) != else_label) or (get(get(code, index + 16), 1) != normal_label) {
    return NONE
  }
  if (get(get(code, index + 22), 1) != end_label) or (get(get(code, index + 27), 1) != end_label) {
    return NONE
  }
  return [counter, bound, get(get(code, index + 9), 1), get(get(code, index), 1), comparison, assignment, end_label]
}

func anys VTime assembly.emit_code(anys VTime code, anys VTime tag, anys VTime target, anys VTime epilogue, anys VTime state) {
  VTime public_int_names = []
  pick(code): candidate {
    if get(candidate, 0) == abi.OP_DECLARE {
      if get(candidate, 1) == 0 {
        add(public_int_names, get(candidate, 2))
      }
    }
  }
  VTime index = 0

  while (index < len(code)) (-1) {
    VTime instruction = get(code, index)
    VTime opcode = get(instruction, 0)

    if opcode == abi.OP_CONST {
      VTime simple_loop = assembly.simple_int_loop_shape(code, index, public_int_names)
      if simple_loop != NONE {
        VTime table_label = assembly.target_table_label(tag, index)
        state = assembly.emit_table(state, assembly.ref_table(table_label, simple_loop[:4]))
        state = assembly.emit(state, assembly.branch_call(target, "apl_rt_public_int_simple_loop", [
          assembly.arg_pointer(table_label),
          assembly.arg_immediate(get(simple_loop, 4)),
          assembly.arg_immediate(get(simple_loop, 5))
        ], assembly.block_label(tag, get(simple_loop, 6)), epilogue))
      }
    }

    if (opcode == abi.OP_LOAD) and (index + 4 < len(code)) {
      VTime index_load = get(code, index + 1)
      VTime offset_const = get(code, index + 2)
      VTime addition = get(code, index + 3)
      VTime getter = get(code, index + 4)
      if (get(index_load, 0) == abi.OP_LOAD) and (get(offset_const, 0) == abi.OP_CONST) {
        if (get(addition, 0) == abi.OP_BINARY) and (get(addition, 1) == 8) {
          if (get(getter, 0) == abi.OP_CALL_BUILTIN) and (get(getter, 2) == 2) {
            if get(abi.BUILTINS, get(getter, 1)) == "get" {
              VTime done = join([".Lapl_get_offset_done_", tag, "_", str(index)], "")
              state = assembly.emit(state, join([
                assembly.call_prefix(target, "apl_rt_public_list_get_offset", [
                  assembly.arg_pointer(assembly.pool_label(get(instruction, 1))),
                  assembly.arg_pointer(assembly.pool_label(get(index_load, 1))),
                  assembly.arg_pointer(assembly.pool_label(get(offset_const, 1)))
                ]),
                "  test eax, eax\n",
                "  jne ", done, "\n"
              ], ""))
              state = assembly.emit_instruction(instruction, index, tag, target, epilogue, state)
              state = assembly.emit_checked(state, target, "apl_rt_binary_load_const", [
                assembly.arg_pointer(assembly.pool_label(get(index_load, 1))),
                assembly.arg_pointer(assembly.pool_label(get(offset_const, 1))),
                assembly.arg_immediate(8)
              ], epilogue)
              state = assembly.emit_instruction(getter, index + 4, tag, target, epilogue, state)
              state = assembly.emit(state, join([done, ":\n"], ""))
              index += 5
              continue
            }
          }
        }
      }
    }

    if (opcode == abi.OP_LOAD) and (index + 3 < len(code)) {
      VTime right = get(code, index + 1)
      VTime binary = get(code, index + 2)
      VTime branch = get(code, index + 3)
      if (get(right, 0) == abi.OP_LOAD) and (get(binary, 0) == abi.OP_BINARY) {
        if (get(branch, 0) == abi.OP_JUMP_IF_FALSE) and (get(binary, 1) <= 5) {
          if (parser.includes_value(public_int_names, get(instruction, 1))) and (parser.includes_value(public_int_names, get(right, 1))) {
            state = assembly.emit_public_int_compare_branch(state, instruction, right, binary, branch, index, tag, target, epilogue)
            index += 4
            continue
          }
        }
      }
    }

    if (opcode == abi.OP_LOAD) and (index + 2 < len(code)) {
      VTime right = get(code, index + 1)
      VTime operation = get(code, index + 2)
      if get(right, 0) == abi.OP_LOAD {
        if get(operation, 0) == abi.OP_BINARY {
          state = assembly.emit_checked(state, target, "apl_rt_binary_load", [
            assembly.arg_pointer(assembly.pool_label(get(instruction, 1))),
            assembly.arg_pointer(assembly.pool_label(get(right, 1))),
            assembly.arg_immediate(get(operation, 1))
          ], epilogue)
          index += 3
          continue
        }
        if (get(operation, 0) == abi.OP_CALL_BUILTIN) and (get(operation, 2) == 2) {
          if get(abi.BUILTINS, get(operation, 1)) == "get" {
            state = assembly.emit_checked(state, target, "apl_rt_builtin_get_named", [
              assembly.arg_pointer(assembly.pool_label(get(instruction, 1))),
              assembly.arg_pointer(assembly.pool_label(get(right, 1)))
            ], epilogue)
            index += 3
            continue
          }
        }
      }
    }

    if (opcode == abi.OP_LOAD) and (index + 2 < len(code)) {
      VTime constant = get(code, index + 1)
      VTime binary = get(code, index + 2)
      if (get(constant, 0) == abi.OP_CONST) and (get(binary, 0) == abi.OP_BINARY) {
        state = assembly.emit_checked(state, target, "apl_rt_binary_load_const", [
          assembly.arg_pointer(assembly.pool_label(get(instruction, 1))),
          assembly.arg_pointer(assembly.pool_label(get(constant, 1))),
          assembly.arg_immediate(get(binary, 1))
        ], epilogue)
        index += 3
        continue
      }
    }

    if (opcode == abi.OP_CONST) and (index + 1 < len(code)) {
      VTime binary = get(code, index + 1)
      if get(binary, 0) == abi.OP_ASSIGN {
        if (get(binary, 2) == 1) or (get(binary, 2) == 2) {
          if parser.includes_value(public_int_names, get(binary, 1)) {
            state = assembly.emit_public_int_literal_update(state, instruction, binary, index, tag, target, epilogue)
            index += 2
            continue
          }
        }
      }
      if get(binary, 0) == abi.OP_BINARY {
        state = assembly.emit_checked(state, target, "apl_rt_binary_const", [
          assembly.arg_pointer(assembly.pool_label(get(instruction, 1))),
          assembly.arg_immediate(get(binary, 1))
        ], epilogue)
        index += 2
        continue
      }
    }

    state = assembly.emit_instruction(instruction, index, tag, target, epilogue, state)
    index += 1
  }

  return state
}

func anys VTime assembly.function_footer(anys VTime target, anys VTime symbol) {
  if assembly.is_windows(target) {
    return ""
  }

  return join([".size ", symbol, ", .-", symbol, "\n"], "")
}

func anys VTime assembly.emit_function(anys VTime function, anys VTime target, anys VTime state) {
  VTime slot = get(function, 0)
  VTime symbol = assembly.function_symbol(slot)
  VTime epilogue = assembly.function_epilogue(slot)
  VTime params = get(function, 2)
  VTime param_table = assembly.param_table_label(slot)
  state = assembly.emit_table(state, assembly.ref_table(param_table, params))
  state = assembly.emit(state, assembly.prologue(target, symbol, false))
  state = assembly.emit_checked(state, target, "apl_rt_function_enter", [assembly.arg_pointer(param_table), assembly.arg_immediate(len(params))], epilogue)
  state = assembly.emit_code(get(function, 3), join(["fn", str(slot)], ""), target, epilogue, state)
  state = assembly.emit(state, join([epilogue, ":\n"], ""))
  state = assembly.emit(state, assembly.epilogue(target))
  return assembly.emit(state, assembly.function_footer(target, symbol))
}

func anys VTime assembly.emit_functions(anys VTime functions, anys VTime target, anys VTime state) {
  pick(functions): function {
    state = assembly.emit_function(function, target, state)
  }

  return state
}

func anys VTime assembly.data_section(anys VTime target, anys VTime pool, anys VTime tables) {
  VTime parts = []

  if assembly.is_windows(target) {
    add(parts, ".section .rdata,\"dr\"\n")
  } else {
    add(parts, ".section .rodata\n")
  }

  add(parts, ".balign 8\n")
  VTime index = 0

  pick(pool): entry {
    add(parts, assembly.pool_record(entry, index))
    index += 1
  }

  pick(tables): table {
    add(parts, table)
    add(parts, "  .balign 8\n")
  }

  return join(parts, "")
}

func anys VTime assembly.emit_image_report(anys VTime image) {
  if abi.image_is_valid(image) != true {
    return [vm.FLOW_FAIL, "invalid native ABI image"]
  }

  VTime target = get(image, 1)
  VTime entry_epilogue = ".Lapl_epilogue_entry"
  VTime state = assembly.state([], [])
  state = assembly.emit(state, join(["# ", assembly.MAGIC, " runtime-abi=", str(assembly.RUNTIME_ABI_VERSION), " target=", get(target, 1), "\n.intel_syntax noprefix\n.text\n"], ""))
  state = assembly.emit(state, assembly.prologue(target, assembly.ENTRY_SYMBOL, true))
  state = assembly.emit_code(get(image, 3), "entry", target, entry_epilogue, state)
  state = assembly.emit(state, join([entry_epilogue, ":\n"], ""))
  state = assembly.emit(state, assembly.call_prefix(target, "apl_rt_finish", []))
  state = assembly.emit(state, assembly.epilogue(target))
  state = assembly.emit(state, assembly.function_footer(target, assembly.ENTRY_SYMBOL))
  state = assembly.emit_functions(get(image, 4), target, state)

  VTime parts = [join(get(state, 0), ""), assembly.data_section(target, get(image, 2), get(state, 1))]

  if assembly.is_windows(target) != true {
    add(parts, ".section .note.GNU-stack,\"\",@progbits\n")
  }

  return [vm.FLOW_OK, join(parts, "")]
}

func anys VTime assembly.emit_encoded_report(anys VTime encoded) {
  VTime decoded = abi.decode_image_report(encoded)

  if get(decoded, 0) != vm.FLOW_OK {
    return decoded
  }

  return assembly.emit_image_report(get(decoded, 1))
}
