# APL VM bootstrap helpers.
# This module executes the small list-based IR from std/ir.apl. It is not the
# final VM, but it proves runtime behavior can move into compiled APL code.

AVStr vm.FLOW_OK = "OK"
AVStr vm.FLOW_STOP = "STOP"
AVStr vm.FLOW_FAIL = "FAIL"
AVStr vm.FLOW_BREAK = "BREAK"
AVStr vm.FLOW_CONTINUE = "CONTINUE"
AVStr vm.FLOW_RETURN = "RETURN"
AVStr vm.FLOW_GO = "GO"
AVStr vm.FLOW_PARK = "PARK"
AVStr vm.KIND_LIST = "LIST_KIND"
AVStr vm.KIND_DICT = "DICT_KIND"
VTime vm.decorator_states = []
VTime vm.decorator_next_id = 1

func anys VTime vm.decorator_reset() {
  vm.decorator_states = []
  vm.decorator_next_id = 1
  return NONE
}

func anys VTime vm.decorator_state_index(anys VTime id) {
  VTime index = 0
  pick(vm.decorator_states): state {
    if get(state, 0) == id {
      return index
    }
    index += 1
  }
  return NONE
}

func anys VTime vm.decorator_event(anys VTime kind, anys VTime name, anys VTime depth, anys VTime protection) {
  VTime entries = [
    ["kind", "Str", protection, [kind]],
    ["name", "Str", protection, [name]],
    ["depth", "Int", protection, [depth]]
  ]
  VTime metadata = dict_new([])
  pick(entries): entry {
    keypl(metadata, get(entry, 0), [get(entry, 1), get(entry, 2)])
  }
  return [dict_new(entries), [vm.KIND_DICT, metadata, protection, protection]]
}

func anys VTime vm.decorator_state_event(anys VTime state, anys VTime kind, anys VTime name, anys VTime depth) {
  return vm.decorator_event(kind, name, depth, get(state, 7))
}

func anys VTime vm.decorator_merge_outer(anys VTime destination, anys VTime source, anys VTime max_depth) {
  pick(vm.env_bindings(source)): binding {
    if get(binding, 5) <= max_depth {
      destination = vm.env_bind(destination, get(binding, 0), get(binding, 1), get(binding, 2), get(binding, 3), get(binding, 4), get(binding, 5))
    }
  }
  return destination
}

func anys VTime vm.decorator_expr_calls(anys VTime expression, anys VTime functions) {
  VTime calls = []
  if expression == NONE {
    return calls
  }
  VTime opcode = ir.expr_opcode(expression)
  if opcode == ir.EXPR_CALL {
    pick(get(expression, 2)): argument {
      pick(vm.decorator_expr_calls(argument, functions)): name {
        add(calls, name)
      }
    }
    add(calls, get(expression, 1))
    return calls
  }
  if opcode == ir.EXPR_CALL_SLOT {
    pick(get(expression, 2)): argument {
      pick(vm.decorator_expr_calls(argument, functions)): name {
        add(calls, name)
      }
    }
    VTime slot = get(expression, 1)
    if (slot >= 0) and (slot < len(vm.func_names(functions))) {
      add(calls, get(vm.func_names(functions), slot))
    } else {
      add(calls, str(slot))
    }
    return calls
  }
  if opcode == ir.EXPR_UNARY {
    return vm.decorator_expr_calls(get(expression, 2), functions)
  }
  if opcode == ir.EXPR_BINARY {
    pick(vm.decorator_expr_calls(get(expression, 2), functions)): name {
      add(calls, name)
    }
    pick(vm.decorator_expr_calls(get(expression, 3), functions)): name {
      add(calls, name)
    }
    return calls
  }
  if opcode == ir.EXPR_LIST {
    pick(get(expression, 1)): item {
      pick(vm.decorator_expr_calls(item, functions)): name {
        add(calls, name)
      }
    }
    return calls
  }
  if opcode == ir.EXPR_INDEX {
    pick(vm.decorator_expr_calls(get(expression, 1), functions)): name {
      add(calls, name)
    }
    pick(vm.decorator_expr_calls(get(expression, 2), functions)): name {
      add(calls, name)
    }
    return calls
  }
  if opcode == ir.EXPR_SLICE {
    VTime index = 1
    while (index <= 4) (-1) {
      pick(vm.decorator_expr_calls(get(expression, index), functions)): name {
        add(calls, name)
      }
      index += 1
    }
    return calls
  }
  if opcode == ir.EXPR_TAG {
    return vm.decorator_expr_calls(get(expression, 1), functions)
  }
  return calls
}

func anys VTime vm.decorator_instruction_calls(anys VTime instruction, anys VTime functions) {
  VTime opcode = ir.opcode(instruction)
  VTime calls = []
  if (opcode == ir.OP_DECL) or (opcode == ir.OP_ASSIGN) {
    return vm.decorator_expr_calls(get(instruction, 3), functions)
  }
  if (opcode == ir.OP_LIST_DECL) or (opcode == ir.OP_VTIME_DECL) {
    return vm.decorator_expr_calls(get(instruction, 2), functions)
  }
  if ((opcode == ir.OP_EXPR) or (opcode == ir.OP_OUT)) or (opcode == ir.OP_RETURN) {
    return vm.decorator_expr_calls(get(instruction, 1), functions)
  }
  if (opcode == ir.OP_STOP) or (opcode == ir.OP_FAIL) {
    return vm.decorator_expr_calls(get(instruction, 1), functions)
  }
  if opcode == ir.OP_ERR_RETURN {
    pick(vm.decorator_expr_calls(get(instruction, 1), functions)): name {
      add(calls, name)
    }
    pick(vm.decorator_expr_calls(get(instruction, 2), functions)): name {
      add(calls, name)
    }
    return calls
  }
  if opcode == ir.OP_IF {
    return vm.decorator_expr_calls(get(instruction, 1), functions)
  }
  if opcode == ir.OP_WHILE {
    pick(vm.decorator_expr_calls(get(instruction, 1), functions)): name {
      add(calls, name)
    }
    pick(vm.decorator_expr_calls(get(instruction, 2), functions)): name {
      add(calls, name)
    }
    return calls
  }
  if opcode == ir.OP_MATCH {
    pick(vm.decorator_expr_calls(get(instruction, 1), functions)): name {
      add(calls, name)
    }
    pick(get(instruction, 2)): case_entry {
      pick(get(case_entry, 0)): pattern {
        pick(vm.decorator_expr_calls(get(pattern, 1), functions)): name {
          add(calls, name)
        }
        if get(pattern, 0) == parser.MATCH_RANGE {
          pick(vm.decorator_expr_calls(get(pattern, 2), functions)): name {
            add(calls, name)
          }
        }
      }
    }
    return calls
  }
  if opcode == ir.OP_PICK {
    return vm.decorator_expr_calls(get(instruction, 1), functions)
  }
  return calls
}

# Expression state is [value, env, output, protection kind, flow].
# A non-OK flow aborts the rest of the containing expression.
func anys VTime vm.expr_ok(anys VTime value, anys VTime env, anys VTime output, anys VTime kind) {
  return [value, env, output, kind, vm.FLOW_OK]
}

func anys VTime vm.expr_flow(anys VTime flow, anys VTime env, anys VTime output) {
  return [NONE, env, output, "AV", flow]
}

func anys VTime vm.expr_is_ok(anys VTime state) {
  return get(state, 4) == vm.FLOW_OK
}

func anys VTime vm.state_from_expr(anys VTime state) {
  return [get(state, 4), get(state, 1), get(state, 2)]
}

func anys VTime vm.new_env() {
  return vm.new_env_with_input([])
}

func anys VTime vm.new_env_with_input(anys VTime inputs) {
  return vm.new_env_with_bound_input(inputs, [])
}

func anys VTime vm.new_env_with_bound_input(anys VTime inputs, anys VTime input_arguments) {
  return [[], inputs, 0, 0, 0, input_arguments]
}

func anys VTime vm.env_bindings(anys VTime env) {
  return get(env, 0)
}

func anys VTime vm.env_names(anys VTime env) {
  VTime names = []

  pick(vm.env_bindings(env)): binding {
    add(names, get(binding, 0))
  }

  return names
}

func anys VTime vm.env_values(anys VTime env) {
  VTime values = []

  pick(vm.env_bindings(env)): binding {
    add(values, get(binding, 1))
  }

  return values
}

func anys VTime vm.env_kinds(anys VTime env) {
  VTime kinds = []

  pick(vm.env_bindings(env)): binding {
    add(kinds, get(binding, 2))
  }

  return kinds
}

func anys VTime vm.env_types(anys VTime env) {
  VTime types = []

  pick(vm.env_bindings(env)): binding {
    add(types, get(binding, 3))
  }

  return types
}

func anys VTime vm.env_initials(anys VTime env) {
  VTime initials = []

  pick(vm.env_bindings(env)): binding {
    add(initials, get(binding, 4))
  }

  return initials
}

func anys VTime vm.env_inputs(anys VTime env) {
  return get(env, 1)
}

func anys VTime vm.env_input_index(anys VTime env) {
  return get(env, 2)
}

func anys VTime vm.env_stdin_index(anys VTime env) {
  return get(env, 4)
}

func anys VTime vm.env_input_arguments(anys VTime env) {
  return get(env, 5)
}

func anys VTime vm.env_depths(anys VTime env) {
  VTime depths = []

  pick(vm.env_bindings(env)): binding {
    add(depths, get(binding, 5))
  }

  return depths
}

func anys VTime vm.env_scope_depth(anys VTime env) {
  return get(env, 3)
}

func anys VTime vm.env_with_input_index(anys VTime env, anys VTime input_index) {
  return [vm.env_bindings(env), vm.env_inputs(env), input_index, vm.env_scope_depth(env), vm.env_stdin_index(env), vm.env_input_arguments(env)]
}

func anys VTime vm.env_read_input(anys VTime env) {
  VTime inputs = vm.env_inputs(env)
  VTime input_index = vm.env_input_index(env)
  VTime stdin_index = vm.env_stdin_index(env)
  VTime slot = input_index + 1
  VTime value = NONE
  VTime from_argument = false

  pick(vm.env_input_arguments(env)): input_argument {
    if get(input_argument, 0) == slot {
      value = get(input_argument, 1)
      from_argument = true
    }
  }

  if from_argument == false {
    if stdin_index < len(inputs) {
      value = get(inputs, stdin_index)
      stdin_index += 1
    }
  }

  VTime next_env = [vm.env_bindings(env), inputs, input_index + 1, vm.env_scope_depth(env), stdin_index, vm.env_input_arguments(env)]
  return [value, next_env, from_argument, slot]
}

func anys VTime vm.env_read_named_input(anys VTime env, anys VTime name) {
  VTime value = NONE
  VTime found = false
  VTime remaining = []

  pick(vm.env_input_arguments(env)): input_argument {
    if (found == false) and (get(input_argument, 0) == name) {
      value = get(input_argument, 1)
      found = true
    } else {
      add(remaining, input_argument)
    }
  }

  VTime next_env = [vm.env_bindings(env), vm.env_inputs(env), vm.env_input_index(env), vm.env_scope_depth(env), vm.env_stdin_index(env), remaining]
  return [value, next_env]
}

func anys VTime vm.env_put(anys VTime env, anys VTime name, anys VTime value) {
  VTime binding = vm.env_binding(env, name)
  VTime depth = vm.env_scope_depth(env)
  VTime kind = "VTime"
  VTime value_type = "VTime"
  VTime initial = value

  if binding != NONE {
    kind = get(binding, 2)
    value_type = get(binding, 3)
    initial = get(binding, 4)
    depth = get(binding, 5)
  }

  return vm.env_bind(env, name, value, kind, value_type, initial, depth)
}

func anys VTime vm.env_put_meta(anys VTime env, anys VTime name, anys VTime value, anys VTime kind, anys VTime value_type) {
  VTime binding = vm.env_binding(env, name)
  VTime depth = vm.env_scope_depth(env)
  VTime initial = value

  if binding != NONE {
    initial = get(binding, 4)
    depth = get(binding, 5)
  }

  return vm.env_bind(env, name, value, kind, value_type, initial, depth)
}

func anys VTime vm.env_declare_meta(anys VTime env, anys VTime name, anys VTime value, anys VTime kind, anys VTime value_type) {
  return vm.env_bind(env, name, value, kind, value_type, value, vm.env_scope_depth(env))
}

func anys VTime vm.env_bind(anys VTime env, anys VTime name, anys VTime value, anys VTime kind, anys VTime value_type, anys VTime initial, anys VTime depth) {
  VTime bindings = []

  pick(vm.env_bindings(env)): binding {
    if (get(binding, 0) != name) or (get(binding, 5) != depth) {
      add(bindings, binding)
    }
  }

  add(bindings, [name, value, kind, value_type, initial, depth])
  return [bindings, vm.env_inputs(env), vm.env_input_index(env), vm.env_scope_depth(env), vm.env_stdin_index(env), vm.env_input_arguments(env)]
}

func anys VTime vm.env_binding_index(anys VTime env, anys VTime name) {
  VTime bindings = vm.env_bindings(env)
  VTime index = len(bindings) - 1

  while (index >= 0) (-1) {
    if get(get(bindings, index), 0) == name {
      return index
    }

    index -= 1
  }

  return NONE
}

func anys VTime vm.env_binding(anys VTime env, anys VTime name) {
  VTime binding_index = vm.env_binding_index(env, name)

  if binding_index == NONE {
    return NONE
  }

  return get(vm.env_bindings(env), binding_index)
}

func anys VTime vm.env_get(anys VTime env, anys VTime name) {
  VTime binding = vm.env_binding(env, name)

  if binding == NONE {
    return NONE
  }

  return get(binding, 1)
}

func anys VTime vm.env_has(anys VTime env, anys VTime name) {
  return vm.env_binding_index(env, name) != NONE
}

func anys VTime vm.env_has_local(anys VTime env, anys VTime name) {
  VTime scope_depth = vm.env_scope_depth(env)

  pick(vm.env_bindings(env)): binding {
    if get(binding, 5) == scope_depth {
      if get(binding, 0) == name {
        return true
      }
    }
  }

  return false
}

func anys VTime vm.env_kind(anys VTime env, anys VTime name) {
  VTime binding = vm.env_binding(env, name)

  if binding == NONE {
    return "VTime"
  }

  return get(binding, 2)
}

func anys VTime vm.env_type(anys VTime env, anys VTime name) {
  VTime binding = vm.env_binding(env, name)

  if binding == NONE {
    return "VTime"
  }

  return get(binding, 3)
}

func anys VTime vm.env_initial(anys VTime env, anys VTime name) {
  VTime binding = vm.env_binding(env, name)

  if binding == NONE {
    return NONE
  }

  return get(binding, 4)
}

func anys VTime vm.env_initial_or_value(anys VTime env, anys VTime name, anys VTime value) {
  VTime initial = vm.env_initial(env, name)

  if initial == NONE {
    return value
  }

  return initial
}

func anys VTime vm.env_begin_scope(anys VTime env) {
  return [vm.env_bindings(env), vm.env_inputs(env), vm.env_input_index(env), vm.env_scope_depth(env) + 1, vm.env_stdin_index(env), vm.env_input_arguments(env)]
}

func anys VTime vm.env_end_scope(anys VTime env) {
  VTime scope_depth = vm.env_scope_depth(env)
  VTime bindings = []

  pick(vm.env_bindings(env)): binding {
    if get(binding, 5) < scope_depth {
      add(bindings, binding)
    }
  }

  return [bindings, vm.env_inputs(env), vm.env_input_index(env), scope_depth - 1, vm.env_stdin_index(env), vm.env_input_arguments(env)]
}

func anys VTime vm.state_end_scope(anys VTime state) {
  VTime flow = get(state, 0)
  VTime env = vm.env_end_scope(get(state, 1))
  VTime output = get(state, 2)

  if flow == vm.FLOW_RETURN {
    return [flow, env, output, get(state, 3), get(state, 4)]
  }

  return [flow, env, output]
}

func anys VTime vm.env_is_public(anys VTime env, anys VTime name) {
  return vm.kind_is_public(vm.env_kind(env, name))
}

func anys VTime vm.is_list_kind(anys VTime kind) {
  return get(kind, 0) == vm.KIND_LIST
}

func anys VTime vm.list_kind(anys VTime kinds) {
  if kinds == NONE {
    return "AV"
  }
  return [vm.KIND_LIST, kinds]
}

func anys VTime vm.list_kind_values(anys VTime kind) {
  return get(kind, 1)
}

func anys VTime vm.list_item_kind(anys VTime kind, anys VTime index) {
  if get(kind, 0) == vm.KIND_DICT {
    VTime entry = get(get(kind, 1), index)
    return vm.max_kind(get(kind, 3), get(entry, 1))
  }
  if vm.is_list_kind(kind) {
    return get(vm.list_kind_values(kind), index)
  }

  return kind
}

func anys VTime vm.list_kind_after_add(anys VTime kind, anys VTime item_kind) {
  if vm.is_list_kind(kind) {
    VTime kinds = vm.list_kind_values(kind)
    add(kinds, item_kind)
    return vm.list_kind(kinds)
  }

  return vm.max_kind(kind, item_kind)
}

func anys VTime vm.list_kind_after_set(anys VTime kind, anys VTime index, anys VTime item_kind) {
  if vm.is_list_kind(kind) {
    VTime kinds = vm.list_kind_values(kind)
    set(kinds, index, item_kind)
    return vm.list_kind(kinds)
  }

  return vm.max_kind(kind, item_kind)
}

func anys VTime vm.list_kind_after_pop(anys VTime kind) {
  if vm.is_list_kind(kind) {
    VTime kinds = vm.list_kind_values(kind)
    VTime ignored = pop(kinds)
    return vm.list_kind(kinds)
  }

  return kind
}

func anys VTime vm.slice_kind_with_bounds(anys VTime kind, anys VTime start_kind, anys VTime end_kind, anys VTime step_kind) {
  return vm.max_kind(vm.max_kind(vm.max_kind(kind, start_kind), end_kind), step_kind)
}

func anys VTime vm.slice_kind(anys VTime kind, anys VTime start, anys VTime end, anys VTime step, anys VTime start_kind, anys VTime end_kind, anys VTime step_kind) {
  if vm.is_list_kind(kind) != true {
    return vm.slice_kind_with_bounds(kind, start_kind, end_kind, step_kind)
  }

  VTime kinds = vm.list_kind_values(kind)

  if start == NONE {
    if end == NONE {
      if step == NONE {
        VTime sliced = kinds[:]
        return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
      }

      VTime sliced = kinds[::step]
      return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
    }

    if step == NONE {
      VTime sliced = kinds[:end]
      return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
    }

    VTime sliced = kinds[:end:step]
    return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
  }

  if end == NONE {
    if step == NONE {
      VTime sliced = kinds[start:]
      return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
    }

    VTime sliced = kinds[start::step]
    return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
  }

  if step == NONE {
    VTime sliced = kinds[start:end]
    return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
  }

  VTime sliced = kinds[start:end:step]
  return vm.slice_kind_with_bounds(vm.list_kind(sliced), start_kind, end_kind, step_kind)
}

func anys VTime vm.aggregate_kind(anys VTime kind) {
  if get(kind, 0) == vm.KIND_DICT {
    return get(kind, 2)
  }
  if vm.is_list_kind(kind) {
    VTime kinds = vm.list_kind_values(kind)
    VTime result = "AV"
    VTime index = 0

    while (index < len(kinds)) (-1) {
      result = vm.max_kind(result, get(kinds, index))
      index += 1
    }

    return result
  }

  return kind
}

func anys VTime vm.kind_is_public(anys VTime kind) {
  VTime plain_kind = vm.aggregate_kind(kind)

  if plain_kind == "ASV" {
    return false
  }

  if plain_kind == "SASV" {
    return false
  }

  return true
}

func anys VTime vm.kind_rank(anys VTime kind) {
  VTime plain_kind = vm.aggregate_kind(kind)

  if plain_kind == "SASV" {
    return 2
  }

  if plain_kind == "ASV" {
    return 1
  }

  return 0
}

func anys VTime vm.max_kind(anys VTime left, anys VTime right) {
  if vm.kind_rank(left) >= vm.kind_rank(right) {
    return left
  }

  return right
}

func anys VTime vm.kind_allows(anys VTime target, anys VTime source) {
  return vm.kind_rank(target) >= vm.kind_rank(source)
}

func anys VTime vm.up_kind(anys VTime kind) {
  if kind == "AV" {
    return "ASV"
  }

  return "SASV"
}

func anys VTime vm.decl_kind(anys VTime decl_keyword) {
  if decl_keyword[0:4] == "SASV" {
    return "SASV"
  }

  if decl_keyword[0:3] == "ASV" {
    return "ASV"
  }

  return "AV"
}

func anys VTime vm.decl_type(anys VTime decl_keyword) {
  if decl_keyword[0:4] == "SASV" {
    return decl_keyword[4:]
  }

  if decl_keyword[0:3] == "ASV" {
    return decl_keyword[3:]
  }

  return decl_keyword[2:]
}

func anys VTime vm.env_without(anys VTime env, anys VTime name) {
  VTime scope_depth = vm.env_scope_depth(env)
  VTime bindings = []

  pick(vm.env_bindings(env)): binding {
    if (get(binding, 0) != name) or (get(binding, 5) != scope_depth) {
      add(bindings, binding)
    }
  }

  return [bindings, vm.env_inputs(env), vm.env_input_index(env), scope_depth, vm.env_stdin_index(env), vm.env_input_arguments(env)]
}

func anys VTime vm.new_functions() {
  return [[], [], [], true]
}

func anys VTime vm.func_names(anys VTime functions) {
  return get(functions, 0)
}

func anys VTime vm.func_params(anys VTime functions) {
  return get(functions, 1)
}

func anys VTime vm.func_bodies(anys VTime functions) {
  return get(functions, 2)
}

func anys VTime vm.functions_ok(anys VTime functions) {
  return get(functions, 3)
}

# The serialized function table deliberately remains four fields.  A running
# VM may append a fifth, private lookup cache after verifier/linker checks have
# completed; artifact encoding and linker transforms continue to ignore it.
func anys VTime vm.function_index_cache(anys VTime functions) {
  if len(functions) >= 5 {
    return get(functions, 4)
  }
  return NONE
}

func anys VTime vm.prepare_function_index(anys VTime functions) {
  VTime existing = vm.function_index_cache(functions)
  if existing != NONE {
    return functions
  }

  VTime index = std::dict_new([])
  VTime names = vm.func_names(functions)
  VTime slot = 0
  pick(names): name {
    std::keypl(index, name, slot)
    slot += 1
  }
  add(functions, index)
  return functions
}

func anys VTime vm.functions_fail(anys VTime functions) {
  return [vm.func_names(functions), vm.func_params(functions), vm.func_bodies(functions), false]
}

func anys VTime vm.func_put(anys VTime functions, anys VTime name, anys VTime params, anys VTime body) {
  VTime names = vm.func_names(functions)
  VTime params_list = vm.func_params(functions)
  VTime bodies = vm.func_bodies(functions)
  add(names, name)
  add(params_list, params)
  add(bodies, body)
  return [names, params_list, bodies, vm.functions_ok(functions)]
}

func anys VTime vm.func_index(anys VTime functions, anys VTime name) {
  VTime cached = vm.function_index_cache(functions)
  if cached != NONE {
    VTime indexed = std::dict_index_named(cached, name)
    if indexed != NONE {
      return indexed
    }
  }

  VTime names = vm.func_names(functions)
  VTime index = len(names) - 1

  while (index >= 0) (-1) {
    if get(names, index) == name {
      return index
    }

    index -= 1
  }

  return NONE
}

func anys VTime vm.func_has(anys VTime functions, anys VTime name) {
  return vm.func_index(functions, name) != NONE
}

func anys VTime vm.collect_functions(anys VTime program) {
  VTime functions = vm.new_functions()

  pick(program): instruction {
    if ir.opcode(instruction) == ir.OP_FUNC {
      if vm.func_has(functions, get(instruction, 1)) {
        return vm.functions_fail(functions)
      }

      functions = vm.func_put(functions, get(instruction, 1), get(instruction, 2), get(instruction, 3))
    }
  }

  return functions
}

func anys VTime vm.collect_entry(anys VTime program) {
  VTime entry = []

  pick(program): instruction {
    if ir.opcode(instruction) != ir.OP_FUNC {
      add(entry, instruction)
    }
  }

  return entry
}

func anys VTime vm.eval_expr(anys VTime expression, anys VTime env, anys VTime output, anys VTime functions) {
  VTime opcode = ir.expr_opcode(expression)

  if opcode == ir.EXPR_UNARY {
    return vm.eval_unary(get(expression, 1), get(expression, 2), env, output, functions)
  }

  if opcode == ir.EXPR_BINARY {
    return vm.eval_binary(get(expression, 1), get(expression, 2), get(expression, 3), env, output, functions)
  }

  if opcode == ir.EXPR_LITERAL {
    return vm.expr_ok(ir.expr_value(expression), env, output, "AV")
  }

  if opcode == ir.EXPR_LOAD {
    return vm.expr_ok(vm.env_get(env, ir.expr_value(expression)), env, output, vm.env_kind(env, ir.expr_value(expression)))
  }

  if opcode == ir.EXPR_SELF {
    VTime name = ir.expr_value(expression)
    return vm.expr_ok(vm.env_get(env, name) == vm.env_initial(env, name), env, output, vm.env_kind(env, name))
  }

  if opcode == ir.EXPR_TAG {
    VTime value_state = vm.eval_expr(get(expression, 1), env, output, functions)

    if vm.expr_is_ok(value_state) != true {
      return value_state
    }

    return vm.expr_ok(get(value_state, 0), get(value_state, 1), get(value_state, 2), vm.max_kind(get(value_state, 3), get(expression, 2)))
  }

  if opcode == ir.EXPR_NONE {
    return vm.expr_ok(NONE, env, output, "AV")
  }

  if opcode == ir.EXPR_INPUT {
    VTime input_state = vm.env_read_input(env)
    return vm.expr_ok(get(input_state, 0), get(input_state, 1), output, "AV")
  }

  if opcode == ir.EXPR_NAMED_INPUT {
    VTime input_state = vm.env_read_named_input(env, get(expression, 2))
    return vm.expr_ok(get(input_state, 0), get(input_state, 1), output, "AV")
  }

  if opcode == ir.EXPR_SECRET_INPUT {
    VTime input_state = vm.env_read_input(env)
    if get(input_state, 2) {
      VTime failed_output = output[:]
      add(failed_output, join(["secret input cannot be supplied by process argument `-", str(get(input_state, 3)), "`"], ""))
      return vm.expr_flow(vm.FLOW_FAIL, get(input_state, 1), failed_output)
    }
    return vm.expr_ok(get(input_state, 0), get(input_state, 1), output, "ASV")
  }

  if opcode == ir.EXPR_CALL {
    if vm.is_builtin_call(get(expression, 1)) {
      return vm.call_builtin(get(expression, 1), get(expression, 2), env, output, functions)
    }

    return vm.call_func(get(expression, 1), get(expression, 2), env, output, functions)
  }

  if opcode == ir.EXPR_CALL_SLOT {
    return vm.call_func_slot(get(expression, 1), get(expression, 2), env, output, functions)
  }

  if opcode == ir.EXPR_LIST {
    VTime values = []
    VTime list_kinds = []

    pick(get(expression, 1)): item_expr {
      VTime item_state = vm.eval_expr(item_expr, env, output, functions)
      env = get(item_state, 1)
      output = get(item_state, 2)

      if vm.expr_is_ok(item_state) != true {
        return vm.expr_flow(get(item_state, 4), env, output)
      }

      add(values, get(item_state, 0))
      add(list_kinds, get(item_state, 3))
    }

    return vm.expr_ok(values, env, output, vm.list_kind(list_kinds))
  }

  if opcode == ir.EXPR_INDEX {
    VTime target_state = vm.eval_expr(get(expression, 1), env, output, functions)
    env = get(target_state, 1)
    output = get(target_state, 2)

    if vm.expr_is_ok(target_state) != true {
      return vm.expr_flow(get(target_state, 4), env, output)
    }

    VTime target = get(target_state, 0)
    VTime index_state = vm.eval_expr(get(expression, 2), env, output, functions)
    env = get(index_state, 1)
    output = get(index_state, 2)

    if vm.expr_is_ok(index_state) != true {
      return vm.expr_flow(get(index_state, 4), env, output)
    }

    VTime index = get(index_state, 0)
    return vm.expr_ok(get(target, index), env, output, vm.max_kind(vm.list_item_kind(get(target_state, 3), index), get(index_state, 3)))
  }

  if opcode == ir.EXPR_SLICE {
    return vm.eval_slice_expr(expression, env, output, functions)
  }

  return vm.expr_ok(NONE, env, output, "AV")
}

func anys VTime vm.eval_slice_expr(anys VTime expression, anys VTime env, anys VTime output, anys VTime functions) {
  VTime target_state = vm.eval_expr(get(expression, 1), env, output, functions)
  env = get(target_state, 1)
  output = get(target_state, 2)

  if vm.expr_is_ok(target_state) != true {
    return vm.expr_flow(get(target_state, 4), env, output)
  }

  VTime target = get(target_state, 0)
  VTime start_state = vm.eval_expr(get(expression, 2), env, output, functions)
  env = get(start_state, 1)
  output = get(start_state, 2)

  if vm.expr_is_ok(start_state) != true {
    return vm.expr_flow(get(start_state, 4), env, output)
  }

  VTime start = get(start_state, 0)
  VTime end_state = vm.eval_expr(get(expression, 3), env, output, functions)
  env = get(end_state, 1)
  output = get(end_state, 2)

  if vm.expr_is_ok(end_state) != true {
    return vm.expr_flow(get(end_state, 4), env, output)
  }

  VTime end = get(end_state, 0)
  VTime step_state = vm.eval_expr(get(expression, 4), env, output, functions)
  env = get(step_state, 1)
  output = get(step_state, 2)

  if vm.expr_is_ok(step_state) != true {
    return vm.expr_flow(get(step_state, 4), env, output)
  }

  VTime step = get(step_state, 0)

  if step == 0 {
    VTime failed_output = output[:]
    add(failed_output, "zero slice step")
    return vm.expr_flow(vm.FLOW_FAIL, env, failed_output)
  }

  if start == NONE {
    if end == NONE {
      if step == NONE {
        return vm.expr_ok(target[:], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
      }

      return vm.expr_ok(target[::step], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
    }

    if step == NONE {
      return vm.expr_ok(target[:end], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
    }

    return vm.expr_ok(target[:end:step], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
  }

  if end == NONE {
    if step == NONE {
      return vm.expr_ok(target[start:], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
    }

    return vm.expr_ok(target[start::step], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
  }

  if step == NONE {
    return vm.expr_ok(target[start:end], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
  }

  return vm.expr_ok(target[start:end:step], env, output, vm.slice_kind(get(target_state, 3), start, end, step, get(start_state, 3), get(end_state, 3), get(step_state, 3)))
}

func anys VTime vm.is_builtin_call(anys VTime name) {
  if (((name == "__decorator_begin") or (name == "__decorator_step")) or (name == "__decorator_done")) or (name == "__decorator_result") or (name == "__decorator_end") {
    return true
  }
  if (((name == "dict_new") or (name == "dict_index_named")) or ((name == "keypl") or (name == "reserve"))) or ((name == "lock") or (name == "unlock")) {
    return true
  }
  if (name == "lockIt") or (name == "unlockIt") {
    return true
  }
  if name == "del" {
    return true
  }
  if contains(name, "raw_") {
    return verifier.builtin_arity(name) >= 0
  }

  if name == "timer_start" {
    return true
  }

  if name == "timer_stop" {
    return true
  }

  if name == "timer_elapsed" {
    return true
  }
  if name == "now_utc" {
    return true
  }
  if name == "data_getline" {
    return true
  }
  if name == "data_count" {
    return true
  }
  if ((((((name == "fs_read") or (name == "fs_read_bytes")) or (name == "fs_write")) or (name == "fs_append")) or (name == "fs_mkdir")) or (name == "fs_canonicalize")) {
    return true
  }
  if ((((((((((((((name == "fs_write_bytes") or (name == "fs_exists")) or (name == "fs_canonicalize")) or (name == "fs_remove")) or (name == "fs_copy")) or (name == "fs_list")) or (name == "fs_is_dir")) or (name == "fs_size")) or (name == "fs_rename")) or (name == "fs_remove_all")) or (name == "process_run")) or (name == "sys_cwd")) or (name == "sys_env")) or (name == "sys_os")) or (name == "sys_arch") {
    return true
  }
  if (((((name == "sys_cpu_count") or (name == "sys_path_separator")) or (name == "sys_pid")) or (name == "sys_hostname")) or (name == "sys_executable")) or (name == "sys_temp_dir") {
    return true
  }
  if (((name == "net_connect") or (name == "net_tls_connect")) or (name == "net_listen")) or (name == "net_accept") {
    return true
  }
  if ((name == "net_udp_bind") or (name == "net_udp_receive_from")) or (name == "net_udp_send_to") {
    return true
  }
  if (((name == "net_send") or (name == "net_receive")) or (name == "net_close")) {
    return true
  }
  if name == "net_set_timeout" {
    return true
  }

  if name == "get" {
    return true
  }

  if name == "len" {
    return true
  }

  if name == "split" {
    return true
  }

  if name == "join" {
    return true
  }

  if name == "contains" {
    return true
  }

  if name == "ord" {
    return true
  }

  if name == "char" {
    return true
  }

  if name == "pow" {
    return true
  }

  if name == "pop" {
    return true
  }

  if name == "add" {
    return true
  }

  if name == "set" {
    return true
  }

  if name == "int" {
    return true
  }

  if name == "float" {
    return true
  }

  if name == "bool" {
    return true
  }

  if name == "str" {
    return true
  }

  if name == "bytes" {
    return true
  }

  if name == "typeof" {
    return true
  }

  if name == "encode" {
    return true
  }

  if name == "sha1" {
    return true
  }

  if name == "sha256" {
    return true
  }

  if name == "sha512" {
    return true
  }
  if name == "sha3_384" {
    return true
  }
  if (((name == "windows_available") or (name == "windows_load_library")) or (name == "windows_get_procedure")) or (name == "windows_call") {
    return true
  }
  if ((name == "windows_create_callback") or (name == "windows_next_callback")) or (name == "windows_destroy_callback") {
    return true
  }
  if (((((name == "windows_close_library") or (name == "windows_retire_handle")) or (name == "windows_adopt_handle")) or (name == "windows_last_error")) or (name == "windows_utf16")) or (name == "windows_message_box") {
    return true
  }
  if name == "windows_create_window_configured" {
    return true
  }
  if (((name == "windows_create_window") or (name == "windows_show_window")) or (name == "windows_destroy_window")) or (name == "windows_run_message_loop") {
    return true
  }
  if name == "windows_pump_messages" {
    return true
  }
  if name == "windows_next_event" {
    return true
  }
  if (((name == "windows_create_control") or (name == "windows_set_window_text")) or (name == "windows_window_text")) or (name == "windows_move_window") {
    return true
  }
  if (((name == "windows_selection") or (name == "windows_set_selection")) or (name == "windows_replace_selection")) or (name == "windows_line_count") {
    return true
  }
  if (name == "windows_set_text_color") or (name == "windows_find_text") {
    return true
  }
  if (((name == "windows_set_background_color") or (name == "windows_set_text_bold")) or (name == "windows_can_undo")) or (name == "windows_undo") {
    return true
  }
  if name == "windows_set_text_font" {
    return true
  }
  if name == "windows_run_process" {
    return true
  }
  if (((name == "windows_start_process") or (name == "windows_poll_process")) or (name == "windows_wait_process")) or (name == "windows_terminate_process") {
    return true
  }
  if (((name == "windows_start_interactive_process") or (name == "windows_write_process_stdin")) or (name == "windows_close_process_stdin")) {
    return true
  }
  if (name == "windows_open_file_dialog") or (name == "windows_save_file_dialog") {
    return true
  }
  if (((name == "windows_create_menu") or (name == "windows_append_menu_item")) or (name == "windows_append_submenu")) or (name == "windows_append_menu_separator") {
    return true
  }
  if (((name == "windows_set_menu") or (name == "windows_set_menu_item_enabled")) or (name == "windows_set_menu_item_checked")) or (name == "windows_destroy_menu") {
    return true
  }
  if ((((name == "windows_wait_event") or (name == "windows_load_icon")) or (name == "windows_load_resource_icon")) or (name == "windows_set_window_icon")) or (name == "windows_destroy_icon") {
    return true
  }
  if name == "windows_set_deferred_close" {
    return true
  }
  if (((name == "windows_set_timer") or (name == "windows_kill_timer")) or (name == "windows_enable_window")) or (name == "windows_invalidate_window") {
    return true
  }
  if (name == "windows_client_size") or (name == "windows_set_minimum_size") {
    return true
  }
  if ((name == "windows_create_accelerators") or (name == "windows_set_accelerators")) or (name == "windows_destroy_accelerators") {
    return true
  }
  if (((name == "windows_can_redo") or (name == "windows_redo")) or (name == "windows_clear_history")) or (name == "windows_event_mask") {
    return true
  }
  if (((name == "windows_set_event_mask") or (name == "windows_first_visible_line")) or (name == "windows_scroll_lines")) or (name == "windows_focus") {
    return true
  }

  if name == "json" {
    return true
  }

  return false
}

func anys VTime vm.decorator_begin(anys VTime target_name, anys VTime target_args, anys VTime display_name, anys VTime arg_list_kind, anys VTime env, anys VTime output, anys VTime functions) {
  if verifier.is_str(target_name) != true {
    add(output, "decorator target name must be Str")
    return vm.expr_flow(vm.FLOW_FAIL, env, output)
  }
  if vm.is_list_kind(arg_list_kind) != true {
    add(output, "decorator target arguments must be a List")
    return vm.expr_flow(vm.FLOW_FAIL, env, output)
  }
  VTime function_index = vm.func_index(functions, target_name)
  if function_index == NONE {
    add(output, join(["unknown decorated function `", target_name, "`"], ""))
    return vm.expr_flow(vm.FLOW_FAIL, env, output)
  }
  VTime params = get(vm.func_params(functions), function_index)
  if len(params) != len(target_args) {
    add(output, join(["decorated function `", target_name, "` expects ", str(len(params)), " arguments, got ", str(len(target_args))], ""))
    return vm.expr_flow(vm.FLOW_FAIL, env, output)
  }
  VTime call_kind = "AV"
  VTime call_env = vm.env_begin_scope(env)
  VTime index = 0
  while (index < len(params)) (-1) {
    VTime arg_kind = vm.list_item_kind(arg_list_kind, index)
    call_kind = vm.max_kind(call_kind, arg_kind)
    call_env = vm.env_declare_meta(call_env, get(params, index), get(target_args, index), arg_kind, "VTime")
    index += 1
  }
  VTime id = vm.decorator_next_id
  vm.decorator_next_id += 1
  VTime body = get(vm.func_bodies(functions), function_index)
  VTime frame = [body, 0, false, "BLOCK"]
  add(vm.decorator_states, [id, target_name, call_env, vm.env_scope_depth(env), [frame], false, NONE, call_kind, [], 0, NONE, len(vm.decorator_states), display_name])
  return vm.expr_ok(id, env, output, "AV")
}

func anys VTime vm.decorator_advance(anys VTime state, anys VTime output, anys VTime functions) {
  VTime event = NONE
  VTime frames = get(state, 4)
  VTime env = get(state, 2)
  VTime target_name = get(state, 12)
  VTime depth = get(state, 11)

  if get(state, 5) {
    event = vm.decorator_state_event(state, "done", target_name, depth)
    return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
  }

  while (true) (-1) {
    if len(frames) == 0 {
      set(state, 5, true)
      set(state, 6, NONE)
      event = vm.decorator_state_event(state, "done", target_name, depth)
      set(state, 4, frames)
      set(state, 2, env)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }

    VTime frame_index = len(frames) - 1
    VTime frame = get(frames, frame_index)
    VTime frame_kind = "BLOCK"
    if len(frame) > 6 {
      if get(frame, 6) == "WHILE" {
        frame_kind = "WHILE"
      }
    }
    if len(frame) > 5 {
      if get(frame, 5) == "PICK" {
        frame_kind = "PICK"
      }
    }

    if frame_kind == "WHILE" {
      VTime phase = get(frame, 7)
      if phase == "BODY" {
        set(frame, 5, get(frame, 5) + 1)
        set(frame, 7, "RUN")
        set(frames, frame_index, frame)
        continue
      }
      if phase == "HANDLER" {
        pop(frames)
        continue
      }
      VTime condition_state = vm.eval_expr(get(frame, 0), env, output, functions)
      env = get(condition_state, 1)
      output = get(condition_state, 2)
      if vm.expr_is_ok(condition_state) != true {
        set(state, 2, env)
        set(state, 4, frames)
        return [get(condition_state, 4), state, env, output, NONE, "AV"]
      }
      if vm.kind_is_public(get(condition_state, 3)) != true {
        add(output, "secret-dependent control flow denied")
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
      }
      VTime selected = NONE
      if get(condition_state, 0) != true {
        if get(frame, 5) == 0 {
          selected = get(frame, 4)
        }
        set(frame, 7, "HANDLER")
      } else {
        if (get(frame, 1) != -1) and (get(frame, 5) >= get(frame, 1)) {
          selected = get(frame, 3)
          set(frame, 7, "HANDLER")
        } else {
          selected = get(frame, 2)
          set(frame, 7, "BODY")
        }
      }
      set(frames, frame_index, frame)
      if selected != NONE {
        env = vm.env_begin_scope(env)
        add(frames, [selected, 0, true, "BLOCK"])
      }
      event = vm.decorator_state_event(state, "while", target_name, depth)
      set(state, 2, env)
      set(state, 4, frames)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }

    if frame_kind == "PICK" {
      if get(frame, 6) == "BODY" {
        set(frame, 6, "RUN")
        set(frames, frame_index, frame)
        continue
      }
      VTime next_index = get(frame, 3)
      VTime items = get(frame, 0)
      if next_index >= len(items) {
        pop(frames)
        continue
      }
      VTime item = get(items, next_index)
      set(frame, 3, next_index + 1)
      set(frame, 6, "BODY")
      set(frames, frame_index, frame)
      env = vm.env_begin_scope(env)
      env = vm.env_declare_meta(env, get(frame, 1), item, vm.list_item_kind(get(frame, 4), next_index), "VTime")
      add(frames, [get(frame, 2), 0, true, "BLOCK"])
      event = vm.decorator_state_event(state, "pick", get(frame, 1), depth)
      set(state, 2, env)
      set(state, 4, frames)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }

    VTime body = get(frame, 0)
    VTime pc = get(frame, 1)
    if pc >= len(body) {
      if get(frame, 2) {
        env = vm.env_end_scope(env)
      }
      pop(frames)
      continue
    }

    VTime instruction = get(body, pc)
    set(frame, 1, pc + 1)
    set(frames, frame_index, frame)

    if len(get(state, 8)) > 0 {
      VTime pending_calls = get(state, 8)
      VTime pending_index = get(state, 9)
      if pending_index < len(pending_calls) {
        VTime call_name = get(pending_calls, pending_index)
        set(state, 9, pending_index + 1)
        set(frame, 1, pc)
        set(frames, frame_index, frame)
        event = vm.decorator_state_event(state, "call", call_name, depth)
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
      }
      set(state, 8, [])
      set(state, 9, 0)
    } else {
      VTime calls = vm.decorator_instruction_calls(instruction, functions)
      if len(calls) > 0 {
        set(state, 8, calls)
        set(state, 9, 1)
        set(frame, 1, pc)
        set(frames, frame_index, frame)
        event = vm.decorator_state_event(state, "call", get(calls, 0), depth)
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
      }
    }

    VTime opcode = ir.opcode(instruction)
    if opcode == ir.OP_IF {
      VTime condition_state = vm.eval_expr(get(instruction, 1), env, output, functions)
      env = get(condition_state, 1)
      output = get(condition_state, 2)
      if vm.expr_is_ok(condition_state) != true {
        set(state, 2, env)
        set(state, 4, frames)
        return [get(condition_state, 4), state, env, output, NONE, "AV"]
      }
      if vm.kind_is_public(get(condition_state, 3)) != true {
        add(output, "secret-dependent control flow denied")
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
      }
      VTime branch = get(instruction, 3)
      if get(condition_state, 0) {
        branch = get(instruction, 2)
      }
      env = vm.env_begin_scope(env)
      add(frames, [branch, 0, true, "BLOCK"])
      event = vm.decorator_state_event(state, "if", target_name, depth)
      set(state, 2, env)
      set(state, 4, frames)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }

    if opcode == ir.OP_WHILE {
      VTime limit_state = vm.eval_expr(get(instruction, 2), env, output, functions)
      env = get(limit_state, 1)
      output = get(limit_state, 2)
      if vm.expr_is_ok(limit_state) != true {
        set(state, 2, env)
        set(state, 4, frames)
        return [get(limit_state, 4), state, env, output, NONE, "AV"]
      }
      if vm.kind_is_public(get(limit_state, 3)) != true {
        add(output, "secret-dependent control flow denied")
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
      }
      if verifier.is_int(get(limit_state, 0)) != true {
        add(output, "while limit must evaluate to Int")
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
      }
      if get(limit_state, 0) < -1 {
        add(output, join(["invalid loop limit `", str(get(limit_state, 0)), "`"], ""))
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
      }
      add(frames, [get(instruction, 1), get(limit_state, 0), get(instruction, 3), get(instruction, 4), get(instruction, 5), 0, "WHILE", "RUN"])
      continue
    }

    if opcode == ir.OP_PICK {
      VTime items_state = vm.eval_expr(get(instruction, 1), env, output, functions)
      env = get(items_state, 1)
      output = get(items_state, 2)
      if vm.expr_is_ok(items_state) != true {
        set(state, 2, env)
        set(state, 4, frames)
        return [get(items_state, 4), state, env, output, NONE, "AV"]
      }
      if vm.kind_is_public(get(items_state, 3)) != true {
        add(output, "secret-dependent control flow denied")
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
      }
      add(frames, [get(items_state, 0), get(instruction, 2), get(instruction, 3), 0, get(items_state, 3), "PICK", "RUN"])
      continue
    }

    if opcode == ir.OP_MATCH {
      VTime match_state = vm.thread_match_branch(instruction, env, output, functions)
      env = get(match_state, 1)
      output = get(match_state, 2)
      if get(match_state, 0) != vm.FLOW_OK {
        set(state, 2, env)
        set(state, 4, frames)
        return [get(match_state, 0), state, env, output, NONE, "AV"]
      }
      env = vm.env_begin_scope(env)
      add(frames, [get(match_state, 3), 0, true, "BLOCK"])
      event = vm.decorator_state_event(state, "match", target_name, depth)
      set(state, 2, env)
      set(state, 4, frames)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }

    VTime instruction_state = vm.exec_instruction(instruction, env, output, functions)
    env = get(instruction_state, 1)
    output = get(instruction_state, 2)
    if get(instruction_state, 0) == vm.FLOW_RETURN {
      set(state, 5, true)
      set(state, 6, get(instruction_state, 3))
      event = vm.decorator_state_event(state, "return", target_name, depth)
      set(state, 2, env)
      set(state, 4, frames)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }
    if get(instruction_state, 0) == vm.FLOW_STOP {
      set(state, 5, true)
      set(state, 6, NONE)
      event = vm.decorator_state_event(state, "stop", target_name, depth)
      set(state, 2, env)
      set(state, 4, frames)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }
    if (get(instruction_state, 0) == vm.FLOW_BREAK) or (get(instruction_state, 0) == vm.FLOW_CONTINUE) {
      VTime is_break = get(instruction_state, 0) == vm.FLOW_BREAK
      VTime target_index = NONE
      VTime search_index = len(frames) - 1
      while (search_index >= 0) (-1) {
        VTime candidate = get(frames, search_index)
        VTime is_loop = false
        if len(candidate) > 6 {
          if get(candidate, 6) == "WHILE" {
            is_loop = true
          }
        }
        if len(candidate) > 5 {
          if get(candidate, 5) == "PICK" {
            is_loop = true
          }
        }
        if is_loop {
          target_index = search_index
          search_index = -1
        } else {
          search_index -= 1
        }
      }
      if target_index == NONE {
        add(output, "break or continue outside loop")
        set(state, 2, env)
        set(state, 4, frames)
        return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
      }
      while (len(frames) > target_index + 1) (-1) {
        VTime unwind = get(frames, len(frames) - 1)
        if (len(unwind) > 3) and (get(unwind, 3) == "BLOCK") {
          if get(unwind, 2) {
            env = vm.env_end_scope(env)
          }
        }
        pop(frames)
      }
      VTime target = get(frames, target_index)
      if is_break {
        if (len(target) > 6) and (get(target, 6) == "WHILE") {
          pop(frames)
        } else {
          pop(frames)
        }
      } else {
        if (len(target) > 6) and (get(target, 6) == "WHILE") {
          set(target, 5, get(target, 5) + 1)
          set(target, 7, "RUN")
        } else {
          set(target, 6, "RUN")
        }
        set(frames, target_index, target)
      }
      event = vm.decorator_state_event(state, "control", target_name, depth)
      set(state, 2, env)
      set(state, 4, frames)
      return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
    }
    if get(instruction_state, 0) != vm.FLOW_OK {
      set(state, 2, env)
      set(state, 4, frames)
      return [get(instruction_state, 0), state, env, output, NONE, "AV"]
    }
    event = vm.decorator_state_event(state, "statement", target_name, depth)
    set(state, 2, env)
    set(state, 4, frames)
    return [vm.FLOW_OK, state, env, output, get(event, 0), get(event, 1)]
  }
  return [vm.FLOW_FAIL, state, env, output, NONE, "AV"]
}

func anys VTime vm.decorator_step_state(anys VTime id, anys VTime caller_env, anys VTime output, anys VTime functions) {
  VTime state_index = vm.decorator_state_index(id)
  if state_index == NONE {
    add(output, join(["unknown or closed decorator state `", str(id), "`"], ""))
    return vm.expr_flow(vm.FLOW_FAIL, caller_env, output)
  }
  VTime state = get(vm.decorator_states, state_index)
  VTime parent_depth = get(state, 3)
  VTime run_env = vm.decorator_merge_outer(get(state, 2), caller_env, parent_depth)
  set(state, 2, run_env)
  VTime advanced = vm.decorator_advance(state, output, functions)
  state = get(advanced, 1)
  run_env = get(advanced, 2)
  output = get(advanced, 3)
  state_index = vm.decorator_state_index(id)
  if state_index != NONE {
    set(vm.decorator_states, state_index, state)
  }
  caller_env = vm.decorator_merge_outer(caller_env, run_env, parent_depth)
  if get(advanced, 0) != vm.FLOW_OK {
    return vm.expr_flow(get(advanced, 0), caller_env, output)
  }
  return vm.expr_ok(get(advanced, 4), caller_env, output, get(advanced, 5))
}

func anys VTime vm.call_decorator_builtin(anys VTime name, anys VTime arg_exprs, anys VTime env, anys VTime output, anys VTime functions) {
  VTime args_state = vm.eval_arg_values(arg_exprs, env, output, functions)
  env = get(args_state, 1)
  output = get(args_state, 2)
  if get(args_state, 4) != vm.FLOW_OK {
    return vm.expr_flow(get(args_state, 4), env, output)
  }
  VTime args = get(args_state, 0)
  if name == "__decorator_begin" {
    if len(args) != 3 {
      add(output, "decorator begin expects a target name, argument List, and display name")
      return vm.expr_flow(vm.FLOW_FAIL, env, output)
    }
    VTime arg_list_kind = vm.list_item_kind(get(args_state, 3), 1)
    return vm.decorator_begin(get(args, 0), get(args, 1), get(args, 2), arg_list_kind, env, output, functions)
  }
  if name == "__decorator_step" {
    if len(args) != 1 {
      add(output, "decorator step expects one state ID")
      return vm.expr_flow(vm.FLOW_FAIL, env, output)
    }
    return vm.decorator_step_state(get(args, 0), env, output, functions)
  }
  if name == "__decorator_done" {
    if len(args) != 1 {
      add(output, "decorator done expects one state ID")
      return vm.expr_flow(vm.FLOW_FAIL, env, output)
    }
    VTime index = vm.decorator_state_index(get(args, 0))
    VTime done = false
    if index != NONE {
      done = get(get(vm.decorator_states, index), 5)
    }
    return vm.expr_ok(done, env, output, "AV")
  }
  if name == "__decorator_result" {
    if len(args) != 3 {
      add(output, "decorator result expects a state ID, return type, and argument List")
      return vm.expr_flow(vm.FLOW_FAIL, env, output)
    }
    VTime index = vm.decorator_state_index(get(args, 0))
    if index == NONE {
      return vm.expr_ok(NONE, env, output, "AV")
    }
    VTime state = get(vm.decorator_states, index)
    return vm.expr_ok(get(state, 6), env, output, get(state, 7))
  }
  if name == "__decorator_end" {
    if len(args) != 1 {
      add(output, "decorator end expects one state ID")
      return vm.expr_flow(vm.FLOW_FAIL, env, output)
    }
    VTime index = vm.decorator_state_index(get(args, 0))
    if index != NONE {
      VTime remaining = []
      VTime current = 0
      pick(vm.decorator_states): state {
        if current != index {
          add(remaining, state)
        }
        current += 1
      }
      vm.decorator_states = remaining
    }
    return vm.expr_ok(NONE, env, output, "AV")
  }
  return vm.expr_flow(vm.FLOW_FAIL, env, output)
}

func anys VTime vm.eval_arg_values(anys VTime arg_exprs, anys VTime env, anys VTime output, anys VTime functions) {
  VTime args = []
  VTime kinds = []

  pick(arg_exprs): arg_expr {
    VTime arg_state = vm.eval_expr(arg_expr, env, output, functions)
    env = get(arg_state, 1)
    output = get(arg_state, 2)

    if vm.expr_is_ok(arg_state) != true {
      return [args, env, output, kinds, get(arg_state, 4)]
    }

    add(args, get(arg_state, 0))
    add(kinds, get(arg_state, 3))
  }

  return [args, env, output, kinds, vm.FLOW_OK]
}

func anys VTime vm.decode_utf8(anys VTime value) {
  VTime chars = []
  VTime index = 0
  while (index < len(value)) (-1) {
    VTime first = value[index]
    VTime width = 0
    VTime code = 0
    VTime minimum = 0
    if first < 128 {
      add(chars, char(first))
      index += 1
      continue
    }
    if (first >= 194) and (first <= 223) {
      width = 2
      code = first - 192
      minimum = 128
    } else if (first >= 224) and (first <= 239) {
      width = 3
      code = first - 224
      minimum = 2048
    } else if (first >= 240) and (first <= 244) {
      width = 4
      code = first - 240
      minimum = 65536
    } else {
      return NONE
    }
    if index + width > len(value) {
      return NONE
    }
    VTime offset = 1
    while (offset < width) (-1) {
      VTime continuation = value[index + offset]
      if (continuation < 128) or (continuation > 191) {
        return NONE
      }
      code = code * 64 + continuation - 128
      offset += 1
    }
    if code < minimum {
      return NONE
    }
    if code > 1114111 {
      return NONE
    }
    if (code >= 55296) and (code <= 57343) {
      return NONE
    }
    add(chars, char(code))
    index += width
  }
  return join(chars, "")
}

func anys VTime vm.call_builtin(anys VTime name, anys VTime arg_exprs, anys VTime env, anys VTime output, anys VTime functions) {
  if (((name == "__decorator_begin") or (name == "__decorator_step")) or (name == "__decorator_done")) or (name == "__decorator_result") or (name == "__decorator_end") {
    return vm.call_decorator_builtin(name, arg_exprs, env, output, functions)
  }
  if (name == "dict_new") or (name == "dict_index_named") {
    return vm.call_dictionary(name, arg_exprs, env, output, functions)
  }
  if (((name == "keypl") or (name == "reserve")) or ((name == "lock") or (name == "unlock"))) or ((name == "lockIt") or (name == "unlockIt")) {
    return vm.call_dictionary(name, arg_exprs, env, output, functions)
  }
  if name == "raw_free" {
    return vm.expr_ok(raw_free(), env, output, "AV")
  }

  if name == "raw_scope_exit" {
    return vm.expr_ok(raw_scope_exit(), env, output, "AV")
  }

  if contains(name, "raw_") {
    VTime arg_state = vm.eval_arg_values(arg_exprs, env, output, functions)
    VTime args = get(arg_state, 0)
    env = get(arg_state, 1)
    output = get(arg_state, 2)
    if get(arg_state, 4) != vm.FLOW_OK {
      return vm.expr_flow(get(arg_state, 4), env, output)
    }

    if name == "raw_malloc" {
      return vm.expr_ok(raw_malloc(get(args, 0)), env, output, "AV")
    }
    if name == "raw_realloc" {
      return vm.expr_ok(raw_realloc(get(args, 0), get(args, 1)), env, output, "AV")
    }
    if name == "raw_load" {
      return vm.expr_ok(raw_load(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
    }
    if name == "raw_mark" {
      return vm.expr_ok(raw_mark(get(args, 0)), env, output, "AV")
    }
    if name == "raw_where" {
      VTime selector = get(args, 1)
      if selector == 2 {
        VTime source_expr = get(arg_exprs, 0)
        if ir.expr_opcode(source_expr) == ir.EXPR_LOAD {
          return vm.expr_ok(ir.expr_value(source_expr), env, output, "AV")
        }
        return vm.expr_ok(NONE, env, output, "AV")
      }
      if selector == 3 {
        return vm.expr_ok(get(args, 0), env, output, get(get(arg_state, 3), 0))
      }
      return vm.expr_ok(raw_where(get(args, 0), selector), env, output, "AV")
    }
    if name == "raw_read" {
      return vm.expr_ok(raw_read(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
    }
    if name == "raw_write" {
      return vm.expr_ok(raw_write(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
    }
    if name == "raw_write_le" {
      return vm.expr_ok(raw_write_le(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
    }
    if name == "raw_call" {
      return vm.expr_ok(raw_call(get(args, 0), get(args, 1)), env, output, "AV")
    }
    if name == "raw_scope_enter" {
      return vm.expr_ok(raw_scope_enter(get(args, 0)), env, output, "AV")
    }
    if name == "raw_scope_leave" {
      return vm.expr_ok(raw_scope_leave(get(args, 0)), env, output, get(get(arg_state, 3), 0))
    }
  }

  if name == "add" {
    VTime list_expr = get(arg_exprs, 0)

    if ir.expr_opcode(list_expr) == ir.EXPR_LOAD {
      VTime add_name = ir.expr_value(list_expr)

      if vm.target_allows_list_mutation(env, add_name) != true {
        return vm.expr_ok(NONE, env, output, "AV")
      }

      VTime value_state = vm.eval_expr(get(arg_exprs, 1), env, output, functions)
      env = get(value_state, 1)
      output = get(value_state, 2)

      if vm.expr_is_ok(value_state) != true {
        return vm.expr_flow(get(value_state, 4), env, output)
      }

      VTime value = get(value_state, 0)
      VTime target = vm.env_get(env, add_name)
      add(target, value)
      return vm.expr_ok(NONE, vm.env_put_meta(env, add_name, target, vm.list_kind_after_add(vm.env_kind(env, add_name), get(value_state, 3)), vm.env_type(env, add_name)), output, "AV")
    }

    return vm.expr_ok(NONE, env, output, "AV")
  }

  if name == "set" {
    VTime list_expr = get(arg_exprs, 0)

    if ir.expr_opcode(list_expr) == ir.EXPR_LOAD {
      VTime set_name = ir.expr_value(list_expr)

      if vm.target_allows_list_mutation(env, set_name) != true {
        return vm.expr_ok(NONE, env, output, "AV")
      }

      VTime index_state = vm.eval_expr(get(arg_exprs, 1), env, output, functions)
      env = get(index_state, 1)
      output = get(index_state, 2)

      if vm.expr_is_ok(index_state) != true {
        return vm.expr_flow(get(index_state, 4), env, output)
      }

      VTime value_state = vm.eval_expr(get(arg_exprs, 2), env, output, functions)
      env = get(value_state, 1)
      output = get(value_state, 2)

      if vm.expr_is_ok(value_state) != true {
        return vm.expr_flow(get(value_state, 4), env, output)
      }

      VTime index = get(index_state, 0)
      VTime target = vm.env_get(env, set_name)
      set(target, index, get(value_state, 0))
      return vm.expr_ok(NONE, vm.env_put_meta(env, set_name, target, vm.list_kind_after_set(vm.env_kind(env, set_name), index, get(value_state, 3)), vm.env_type(env, set_name)), output, "AV")
    }

    return vm.expr_ok(NONE, env, output, "AV")
  }

  if name == "pop" {
    VTime list_expr = get(arg_exprs, 0)

    if ir.expr_opcode(list_expr) == ir.EXPR_LOAD {
      VTime pop_name = ir.expr_value(list_expr)

      if vm.target_allows_list_mutation(env, pop_name) != true {
        return vm.expr_ok(NONE, env, output, "AV")
      }

      VTime target = vm.env_get(env, pop_name)
      VTime value = pop(target)
      VTime item_kind = vm.list_item_kind(vm.env_kind(env, pop_name), len(target))
      return vm.expr_ok(value, vm.env_put_meta(env, pop_name, target, vm.list_kind_after_pop(vm.env_kind(env, pop_name)), vm.env_type(env, pop_name)), output, item_kind)
    }

    return vm.expr_ok(NONE, env, output, "AV")
  }

  if name == "del" {
    VTime list_expr = get(arg_exprs, 0)
    VTime del_name = ir.expr_value(list_expr)
    VTime index_state = vm.eval_expr(get(arg_exprs, 1), env, output, functions)
    if vm.expr_is_ok(index_state) != true {
      return index_state
    }
    env = get(index_state, 1)
    output = get(index_state, 2)
    VTime target = vm.env_get(env, del_name)
    VTime kind = vm.max_kind(vm.env_kind(env, del_name), get(index_state, 3))
    VTime removed = del(target, get(index_state, 0))
    return vm.expr_ok(removed, vm.env_put_meta(env, del_name, target, kind, vm.env_type(env, del_name)), output, kind)
  }

  VTime args_state = vm.eval_arg_values(arg_exprs, env, output, functions)
  env = get(args_state, 1)
  output = get(args_state, 2)

  if get(args_state, 4) != vm.FLOW_OK {
    return vm.expr_flow(get(args_state, 4), env, output)
  }

  VTime args = get(args_state, 0)

  if name == "timer_start" {
    return vm.expr_ok(host::timer_start(), env, output, "AV")
  }

  if name == "timer_stop" {
    return vm.expr_ok(host::timer_stop(), env, output, "AV")
  }

  if name == "timer_elapsed" {
    return vm.expr_ok(host::timer_elapsed(), env, output, "AV")
  }
  if name == "now_utc" {
    return vm.expr_ok(host::now_utc(), env, output, "AV")
  }

  if name == "get" {
    if len(args) == 3 {
      VTime protection = vm.max_kind(vm.max_kind(vm.list_item_kind(get(get(args_state, 3), 0), get(args, 1)), get(get(args_state, 3), 1)), get(get(args_state, 3), 2))
      return vm.expr_ok(get(get(args, 0), get(args, 1), get(args, 2)), env, output, protection)
    }
    return vm.expr_ok(get(get(args, 0), get(args, 1)), env, output, vm.max_kind(vm.list_item_kind(get(get(args_state, 3), 0), get(args, 1)), get(get(args_state, 3), 1)))
  }

  if name == "len" {
    return vm.expr_ok(len(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "typeof" {
    return vm.expr_ok(std::typeof(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "split" {
    return vm.expr_ok(split(get(args, 0), get(args, 1)), env, output, vm.max_kind(get(get(args_state, 3), 0), get(get(args_state, 3), 1)))
  }

  if name == "join" {
    return vm.expr_ok(join(get(args, 0), get(args, 1)), env, output, vm.max_kind(get(get(args_state, 3), 0), get(get(args_state, 3), 1)))
  }

  if name == "contains" {
    return vm.expr_ok(contains(get(args, 0), get(args, 1)), env, output, vm.max_kind(get(get(args_state, 3), 0), get(get(args_state, 3), 1)))
  }

  if name == "ord" {
    return vm.expr_ok(ord(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "char" {
    return vm.expr_ok(char(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "pow" {
    VTime base = get(args, 0)
    VTime exponent = get(args, 1)
    VTime kind = vm.max_kind(get(get(args_state, 3), 0), get(get(args_state, 3), 1))
    return vm.expr_ok(std::pow(base, exponent), env, output, kind)
  }

  if name == "int" {
    return vm.expr_ok(int(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "float" {
    return vm.expr_ok(float(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "bool" {
    return vm.expr_ok(bool(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "str" {
    return vm.expr_ok(str(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "bytes" {
    return vm.expr_ok(bytes(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  if name == "encode" {
    VTime target = get(args, 0)
    VTime value = get(args, 1)
    VTime protection = vm.max_kind(get(get(args_state, 3), 0), get(get(args_state, 3), 1))
    if (target == "Str") or (target == "str") {
      if std::typeof(value) == "Bytes" {
        return vm.expr_ok(vm.decode_utf8(value), env, output, protection)
      }
      return vm.expr_ok(str(value), env, output, protection)
    }
    if (target == "utf8") or (target == "UTF8") {
      return vm.expr_ok(vm.decode_utf8(value), env, output, protection)
    }
    if (target == "Int") or (target == "int") {
      return vm.expr_ok(int(value), env, output, protection)
    }
    if (target == "Float") or (target == "float") {
      return vm.expr_ok(float(value), env, output, protection)
    }
    if (target == "Bool") or (target == "bool") {
      return vm.expr_ok(bool(value), env, output, protection)
    }
    if (target == "Bytes") or (target == "bytes") {
      return vm.expr_ok(bytes(value), env, output, protection)
    }
    if (target == "Json") or (target == "json") {
      return vm.expr_ok(json(value), env, output, protection)
    }
    return vm.expr_ok(NONE, env, output, protection)
  }

  if (((name == "sha1") or (name == "sha256")) or (name == "sha512")) or (name == "sha3_384") {
    if name == "sha1" {
      return vm.expr_ok(std::sha1(get(args, 0)), env, output, get(get(args_state, 3), 0))
    }
    if name == "sha256" {
      return vm.expr_ok(std::sha256(get(args, 0)), env, output, get(get(args_state, 3), 0))
    }
    if name == "sha512" {
      return vm.expr_ok(std::sha512(get(args, 0)), env, output, get(get(args_state, 3), 0))
    }
    return vm.expr_ok(std::sha3_384(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }
  if name == "fs_read" {
    return vm.expr_ok(host::fs_read(get(args, 0)), env, output, "AV")
  }
  if name == "data_getline" {
    return vm.expr_ok(host::data_getline(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "data_count" {
    return vm.expr_ok(host::data_count(get(args, 0)), env, output, "AV")
  }
  if name == "fs_read_bytes" {
    return vm.expr_ok(host::fs_read_bytes(get(args, 0)), env, output, "AV")
  }
  if name == "fs_write" {
    return vm.expr_ok(host::fs_write(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "fs_append" {
    return vm.expr_ok(host::fs_append(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "fs_write_bytes" {
    return vm.expr_ok(host::fs_write_bytes(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "fs_exists" {
    return vm.expr_ok(host::fs_exists(get(args, 0)), env, output, "AV")
  }
  if name == "fs_canonicalize" {
    return vm.expr_ok(host::fs_canonicalize(get(args, 0)), env, output, "AV")
  }
  if name == "fs_remove" {
    return vm.expr_ok(host::fs_remove(get(args, 0)), env, output, "AV")
  }
  if name == "fs_mkdir" {
    return vm.expr_ok(host::fs_mkdir(get(args, 0)), env, output, "AV")
  }
  if name == "fs_copy" {
    return vm.expr_ok(host::fs_copy(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "fs_list" {
    return vm.expr_ok(host::fs_list(get(args, 0)), env, output, "AV")
  }
  if name == "fs_is_dir" {
    return vm.expr_ok(host::fs_is_dir(get(args, 0)), env, output, "AV")
  }
  if name == "fs_size" {
    return vm.expr_ok(host::fs_size(get(args, 0)), env, output, "AV")
  }
  if name == "fs_rename" {
    return vm.expr_ok(host::fs_rename(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "fs_remove_all" {
    return vm.expr_ok(host::fs_remove_all(get(args, 0)), env, output, "AV")
  }
  if name == "process_run" {
    return vm.expr_ok(host::process_run(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "sys_cwd" {
    return vm.expr_ok(host::cwd(), env, output, "AV")
  }
  if name == "sys_env" {
    return vm.expr_ok(host::env(get(args, 0)), env, output, "AV")
  }
  if name == "sys_os" {
    return vm.expr_ok(host::os(), env, output, "AV")
  }
  if name == "sys_arch" {
    return vm.expr_ok(host::arch(), env, output, "AV")
  }
  if name == "sys_cpu_count" {
    return vm.expr_ok(host::cpu_count(), env, output, "AV")
  }
  if name == "sys_path_separator" {
    return vm.expr_ok(host::path_separator(), env, output, "AV")
  }
  if name == "sys_pid" {
    return vm.expr_ok(host::pid(), env, output, "AV")
  }
  if name == "sys_hostname" {
    return vm.expr_ok(host::hostname(), env, output, "AV")
  }
  if name == "sys_executable" {
    return vm.expr_ok(host::executable(), env, output, "AV")
  }
  if name == "sys_temp_dir" {
    return vm.expr_ok(host::temp_dir(), env, output, "AV")
  }
  if name == "net_connect" {
    return vm.expr_ok(host::net_connect(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "net_tls_connect" {
    return vm.expr_ok(host::net_tls_connect(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "net_listen" {
    return vm.expr_ok(host::net_listen(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "net_udp_bind" {
    return vm.expr_ok(host::net_udp_bind(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "net_accept" {
    return vm.expr_ok(host::net_accept(get(args, 0)), env, output, "AV")
  }
  if name == "net_send" {
    return vm.expr_ok(host::net_send(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "net_receive" {
    return vm.expr_ok(host::net_receive(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "net_udp_send_to" {
    return vm.expr_ok(host::net_udp_send_to(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "net_udp_receive_from" {
    return vm.expr_ok(host::net_udp_receive_from(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "net_close" {
    return vm.expr_ok(host::net_close(get(args, 0)), env, output, "AV")
  }
  if name == "net_set_timeout" {
    return vm.expr_ok(host::net_set_timeout(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_available" {
    return vm.expr_ok(std::windows_available(), env, output, "AV")
  }
  if name == "windows_load_library" {
    return vm.expr_ok(std::windows_load_library(get(args, 0)), env, output, "AV")
  }
  if name == "windows_get_procedure" {
    return vm.expr_ok(std::windows_get_procedure(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "windows_create_callback" {
    return vm.expr_ok(std::windows_create_callback(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_next_callback" {
    return vm.expr_ok(std::windows_next_callback(get(args, 0)), env, output, "AV")
  }
  if name == "windows_destroy_callback" {
    return vm.expr_ok(std::windows_destroy_callback(get(args, 0)), env, output, "AV")
  }
  if name == "windows_call" {
    return vm.expr_ok(std::windows_call(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_close_library" {
    return vm.expr_ok(std::windows_close_library(get(args, 0)), env, output, "AV")
  }
  if name == "windows_retire_handle" {
    return vm.expr_ok(std::windows_retire_handle(get(args, 0)), env, output, "AV")
  }
  if name == "windows_adopt_handle" {
    return vm.expr_ok(std::windows_adopt_handle(get(args, 0)), env, output, "AV")
  }
  if name == "windows_last_error" {
    return vm.expr_ok(std::windows_last_error(), env, output, "AV")
  }
  if name == "windows_utf16" {
    return vm.expr_ok(std::windows_utf16(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }
  if name == "windows_message_box" {
    return vm.expr_ok(std::windows_message_box(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_create_window" {
    return vm.expr_ok(std::windows_create_window(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_create_window_configured" {
    return vm.expr_ok(std::windows_create_window_configured(get(args, 0), get(args, 1), get(args, 2), get(args, 3), get(args, 4), get(args, 5), get(args, 6)), env, output, "AV")
  }
  if name == "windows_show_window" {
    return vm.expr_ok(std::windows_show_window(get(args, 0)), env, output, "AV")
  }
  if name == "windows_destroy_window" {
    return vm.expr_ok(std::windows_destroy_window(get(args, 0)), env, output, "AV")
  }
  if name == "windows_run_message_loop" {
    return vm.expr_ok(std::windows_run_message_loop(), env, output, "AV")
  }
  if name == "windows_pump_messages" {
    return vm.expr_ok(std::windows_pump_messages(), env, output, "AV")
  }
  if name == "windows_next_event" {
    return vm.expr_ok(std::windows_next_event(), env, output, "AV")
  }
  if name == "windows_create_control" {
    return vm.expr_ok(std::windows_create_control(get(args, 0), get(args, 1), get(args, 2), get(args, 3), get(args, 4), get(args, 5), get(args, 6), get(args, 7), get(args, 8), get(args, 9)), env, output, "AV")
  }
  if name == "windows_set_window_text" {
    return vm.expr_ok(std::windows_set_window_text(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_window_text" {
    return vm.expr_ok(std::windows_window_text(get(args, 0)), env, output, "AV")
  }
  if name == "windows_move_window" {
    return vm.expr_ok(std::windows_move_window(get(args, 0), get(args, 1), get(args, 2), get(args, 3), get(args, 4), get(args, 5)), env, output, "AV")
  }
  if name == "windows_selection" {
    return vm.expr_ok(std::windows_selection(get(args, 0)), env, output, "AV")
  }
  if name == "windows_set_selection" {
    return vm.expr_ok(std::windows_set_selection(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_replace_selection" {
    return vm.expr_ok(std::windows_replace_selection(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_line_count" {
    return vm.expr_ok(std::windows_line_count(get(args, 0)), env, output, "AV")
  }
  if name == "windows_set_text_color" {
    return vm.expr_ok(std::windows_set_text_color(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "windows_set_background_color" {
    return vm.expr_ok(std::windows_set_background_color(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "windows_set_text_bold" {
    return vm.expr_ok(std::windows_set_text_bold(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "windows_set_text_font" {
    return vm.expr_ok(std::windows_set_text_font(get(args, 0), get(args, 1), get(args, 2), get(args, 3), get(args, 4)), env, output, "AV")
  }
  if name == "windows_run_process" {
    return vm.expr_ok(std::windows_run_process(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "windows_start_process" {
    return vm.expr_ok(std::windows_start_process(get(args, 0), get(args, 1), get(args, 2), get(args, 3)), env, output, "AV")
  }
  if name == "windows_start_interactive_process" {
    return vm.expr_ok(std::windows_start_interactive_process(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_write_process_stdin" {
    return vm.expr_ok(std::windows_write_process_stdin(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_close_process_stdin" {
    return vm.expr_ok(std::windows_close_process_stdin(get(args, 0)), env, output, "AV")
  }
  if name == "windows_poll_process" {
    return vm.expr_ok(std::windows_poll_process(get(args, 0)), env, output, "AV")
  }
  if name == "windows_wait_process" {
    return vm.expr_ok(std::windows_wait_process(get(args, 0)), env, output, "AV")
  }
  if name == "windows_terminate_process" {
    return vm.expr_ok(std::windows_terminate_process(get(args, 0)), env, output, "AV")
  }
  if name == "windows_open_file_dialog" {
    return vm.expr_ok(std::windows_open_file_dialog(get(args, 0), get(args, 1), get(args, 2), get(args, 3), get(args, 4), get(args, 5), get(args, 6)), env, output, "AV")
  }
  if name == "windows_save_file_dialog" {
    return vm.expr_ok(std::windows_save_file_dialog(get(args, 0), get(args, 1), get(args, 2), get(args, 3), get(args, 4), get(args, 5), get(args, 6)), env, output, "AV")
  }
  if name == "windows_create_menu" {
    return vm.expr_ok(std::windows_create_menu(get(args, 0)), env, output, "AV")
  }
  if name == "windows_append_menu_item" {
    return vm.expr_ok(std::windows_append_menu_item(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_append_submenu" {
    return vm.expr_ok(std::windows_append_submenu(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_append_menu_separator" {
    return vm.expr_ok(std::windows_append_menu_separator(get(args, 0)), env, output, "AV")
  }
  if name == "windows_set_menu" {
    return vm.expr_ok(std::windows_set_menu(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_set_menu_item_enabled" {
    return vm.expr_ok(std::windows_set_menu_item_enabled(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_set_menu_item_checked" {
    return vm.expr_ok(std::windows_set_menu_item_checked(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_destroy_menu" {
    return vm.expr_ok(std::windows_destroy_menu(get(args, 0)), env, output, "AV")
  }
  if name == "windows_wait_event" {
    return vm.expr_ok(std::windows_wait_event(), env, output, "AV")
  }
  if name == "windows_load_icon" {
    return vm.expr_ok(std::windows_load_icon(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_load_resource_icon" {
    return vm.expr_ok(std::windows_load_resource_icon(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_set_window_icon" {
    return vm.expr_ok(std::windows_set_window_icon(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_destroy_icon" {
    return vm.expr_ok(std::windows_destroy_icon(get(args, 0)), env, output, "AV")
  }
  if name == "windows_set_deferred_close" {
    return vm.expr_ok(std::windows_set_deferred_close(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_set_timer" {
    return vm.expr_ok(std::windows_set_timer(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_kill_timer" {
    return vm.expr_ok(std::windows_kill_timer(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_enable_window" {
    return vm.expr_ok(std::windows_enable_window(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_invalidate_window" {
    return vm.expr_ok(std::windows_invalidate_window(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_client_size" {
    return vm.expr_ok(std::windows_client_size(get(args, 0)), env, output, "AV")
  }
  if name == "windows_set_minimum_size" {
    return vm.expr_ok(std::windows_set_minimum_size(get(args, 0), get(args, 1), get(args, 2)), env, output, "AV")
  }
  if name == "windows_create_accelerators" {
    return vm.expr_ok(std::windows_create_accelerators(get(args, 0)), env, output, "AV")
  }
  if name == "windows_set_accelerators" {
    return vm.expr_ok(std::windows_set_accelerators(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_destroy_accelerators" {
    return vm.expr_ok(std::windows_destroy_accelerators(get(args, 0)), env, output, "AV")
  }
  if name == "windows_can_undo" {
    return vm.expr_ok(std::windows_can_undo(get(args, 0)), env, output, "AV")
  }
  if name == "windows_undo" {
    return vm.expr_ok(std::windows_undo(get(args, 0)), env, output, "AV")
  }
  if name == "windows_can_redo" {
    return vm.expr_ok(std::windows_can_redo(get(args, 0)), env, output, "AV")
  }
  if name == "windows_redo" {
    return vm.expr_ok(std::windows_redo(get(args, 0)), env, output, "AV")
  }
  if name == "windows_clear_history" {
    return vm.expr_ok(std::windows_clear_history(get(args, 0)), env, output, "AV")
  }
  if name == "windows_event_mask" {
    return vm.expr_ok(std::windows_event_mask(get(args, 0)), env, output, "AV")
  }
  if name == "windows_set_event_mask" {
    return vm.expr_ok(std::windows_set_event_mask(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_first_visible_line" {
    return vm.expr_ok(std::windows_first_visible_line(get(args, 0)), env, output, "AV")
  }
  if name == "windows_scroll_lines" {
    return vm.expr_ok(std::windows_scroll_lines(get(args, 0), get(args, 1)), env, output, "AV")
  }
  if name == "windows_focus" {
    return vm.expr_ok(std::windows_focus(get(args, 0)), env, output, "AV")
  }
  if name == "windows_find_text" {
    return vm.expr_ok(std::windows_find_text(get(args, 0), get(args, 1), get(args, 2), get(args, 3), get(args, 4), get(args, 5)), env, output, "AV")
  }

  if name == "json" {
    return vm.expr_ok(json(get(args, 0)), env, output, get(get(args_state, 3), 0))
  }

  return vm.expr_ok(NONE, env, output, "AV")
}

func anys VTime vm.eval_unary(anys VTime op, anys VTime value_expr, anys VTime env, anys VTime output, anys VTime functions) {
  VTime value_state = vm.eval_expr(value_expr, env, output, functions)
  env = get(value_state, 1)
  output = get(value_state, 2)

  if vm.expr_is_ok(value_state) != true {
    return vm.expr_flow(get(value_state, 4), env, output)
  }

  VTime value = get(value_state, 0)

  if op == "-" {
    return vm.expr_ok(value - value - value, env, output, get(value_state, 3))
  }

  if op == "not" {
    return vm.expr_ok(not value, env, output, get(value_state, 3))
  }

  if op == "^" {
    return vm.expr_ok(^value, env, output, get(value_state, 3))
  }

  return vm.expr_ok(NONE, env, output, "AV")
}

func anys VTime vm.eval_binary(anys VTime op, anys VTime left_expr, anys VTime right_expr, anys VTime env, anys VTime output, anys VTime functions) {
  VTime left_state = vm.eval_expr(left_expr, env, output, functions)
  env = get(left_state, 1)
  output = get(left_state, 2)

  if vm.expr_is_ok(left_state) != true {
    return vm.expr_flow(get(left_state, 4), env, output)
  }

  VTime left = get(left_state, 0)
  VTime right_state = vm.eval_expr(right_expr, env, output, functions)
  env = get(right_state, 1)
  output = get(right_state, 2)

  if vm.expr_is_ok(right_state) != true {
    return vm.expr_flow(get(right_state, 4), env, output)
  }

  VTime right = get(right_state, 0)

  if op == "==" {
    return vm.expr_ok(left == right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "!=" {
    return vm.expr_ok(left != right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == ">" {
    return vm.expr_ok(left > right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "<" {
    return vm.expr_ok(left < right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == ">=" {
    return vm.expr_ok(left >= right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "<=" {
    return vm.expr_ok(left <= right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "and" {
    return vm.expr_ok(left and right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "or" {
    return vm.expr_ok(left or right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "+" {
    return vm.expr_ok(left + right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "-" {
    return vm.expr_ok(left - right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "*" {
    return vm.expr_ok(left * right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "/" {
    return vm.expr_ok(left / right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "%" {
    return vm.expr_ok(left % right, env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  if op == "**" {
    return vm.expr_ok(pow(left, right), env, output, vm.max_kind(get(left_state, 3), get(right_state, 3)))
  }

  return vm.expr_ok(NONE, env, output, "AV")
}

func anys VTime vm.call_func(anys VTime name, anys VTime arg_exprs, anys VTime env, anys VTime output, anys VTime functions) {
  VTime function_index = vm.func_index(functions, name)

  if function_index == NONE {
    return vm.expr_ok(NONE, env, output, "AV")
  }

  return vm.call_func_slot(function_index, arg_exprs, env, output, functions)
}

func anys VTime vm.call_func_slot(anys VTime function_index, anys VTime arg_exprs, anys VTime env, anys VTime output, anys VTime functions) {
  if function_index < 0 {
    return vm.expr_ok(NONE, env, output, "AV")
  }

  if function_index >= len(vm.func_names(functions)) {
    return vm.expr_ok(NONE, env, output, "AV")
  }

  VTime params = get(vm.func_params(functions), function_index)
  VTime body = get(vm.func_bodies(functions), function_index)
  VTime args_state = vm.eval_arg_values(arg_exprs, env, output, functions)
  env = get(args_state, 1)
  output = get(args_state, 2)

  if get(args_state, 4) != vm.FLOW_OK {
    return vm.expr_flow(get(args_state, 4), env, output)
  }

  VTime args = get(args_state, 0)
  VTime arg_kinds = get(args_state, 3)
  VTime call_kind = "AV"
  pick(arg_kinds): arg_kind {
    call_kind = vm.max_kind(call_kind, arg_kind)
  }


  VTime call_env = vm.env_begin_scope(env)
  VTime index = 0

  while (index < len(params)) (-1) {
    call_env = vm.env_declare_meta(call_env, get(params, index), get(args, index), get(arg_kinds, index), "VTime")
    index += 1
  }

  VTime state = vm.run_ir_state(body, call_env, output, functions)
  VTime caller_env = vm.env_end_scope(get(state, 1))
  output = get(state, 2)

  if get(state, 0) == vm.FLOW_RETURN {
    return vm.expr_ok(get(state, 3), caller_env, output, call_kind)
  }

  if get(state, 0) != vm.FLOW_OK {
    return vm.expr_flow(get(state, 0), caller_env, output)
  }

  return vm.expr_ok(NONE, caller_env, output, call_kind)
}

func anys VTime vm.apply_assign(anys VTime current, anys VTime op, anys VTime value) {
  if op == "=" {
    return value
  }

  if op == "+=" {
    return current + value
  }

  if op == "-=" {
    return current - value
  }

  if op == "*=" {
    return current * value
  }

  if op == "/=" {
    return current / value
  }

  if op == "%=" {
    return current % value
  }

  return NONE
}

func anys VTime vm.is_compound_assign(anys VTime op) {
  return op != "="
}

func anys VTime vm.type_allows_compound(anys VTime value_type) {
  if value_type == "Int" {
    return true
  }

  if value_type == "Float" {
    return true
  }

  return false
}

func anys VTime vm.target_allows_assignment(anys VTime env, anys VTime name, anys VTime op) {
  VTime value_type = vm.env_type(env, name)

  if value_type == "List" {
    return false
  }

  if value_type == "VTime" {
    return true
  }

  if vm.is_compound_assign(op) {
    if vm.env_kind(env, name) != "AV" {
      return false
    }

    return vm.type_allows_compound(value_type)
  }

  return true
}

func anys VTime vm.target_allows_list_mutation(anys VTime env, anys VTime name) {
  if vm.env_has(env, name) != true {
    return false
  }

  if vm.env_type(env, name) == "List" {
    return true
  }

  if vm.env_type(env, name) == "VTime" {
    return true
  }

  return false
}

func anys VTime vm.is_av_str_target(anys VTime env, anys VTime name) {
  if vm.env_has(env, name) != true {
    return false
  }

  if vm.env_kind(env, name) != "AV" {
    return false
  }

  return vm.env_type(env, name) == "Str"
}

func anys VTime vm.coerce_value(anys VTime value, anys VTime value_type) {
  if value == NONE {
    return NONE
  }

  if value_type == "Int" {
    return int(value)
  }

  if value_type == "Float" {
    return float(value)
  }

  if value_type == "Bool" {
    return bool(value)
  }

  if value_type == "Str" {
    return str(value)
  }

  if value_type == "Bytes" {
    return bytes(value)
  }

  if value_type == "Json" {
    return json(value)
  }

  return value
}

func anys VTime vm.coerce_state(anys VTime value_state, anys VTime value_type) {
  return [vm.coerce_value(get(value_state, 0), value_type), get(value_state, 1), get(value_state, 2), get(value_state, 3), get(value_state, 4)]
}

func anys VTime vm.render_output(anys VTime value) {
  if value == NONE {
    return "NONE"
  }

  return str(value)
}

func anys VTime vm.add_public_reason(anys VTime output, anys VTime value_state, anys VTime fallback) {
  VTime next_output = get(value_state, 2)

  if vm.kind_is_public(get(value_state, 3)) != true {
    add(next_output, "DENIED")
    return next_output
  }

  VTime value = get(value_state, 0)

  if value == NONE {
    if fallback != NONE {
      add(next_output, fallback)
    }

    return next_output
  }

  add(next_output, str(value))
  return next_output
}

func anys VTime vm.exec_instruction(anys VTime instruction, anys VTime env, anys VTime output, anys VTime functions) {
  VTime opcode = ir.opcode(instruction)

  if opcode == ir.OP_DECL {
    VTime decl_keyword = get(instruction, 1)
    VTime name = get(instruction, 2)

    if vm.env_has_local(env, name) {
      return [vm.FLOW_FAIL, env, output]
    }

    VTime value_state = vm.eval_expr(get(instruction, 3), env, output, functions)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    value_state = vm.coerce_state(value_state, vm.decl_type(decl_keyword))
    VTime value = get(value_state, 0)
    env = get(value_state, 1)
    output = get(value_state, 2)
    VTime target_kind = vm.decl_kind(decl_keyword)

    if vm.kind_allows(target_kind, get(value_state, 3)) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    return [vm.FLOW_OK, vm.env_declare_meta(env, name, value, target_kind, vm.decl_type(decl_keyword)), output]
  }

  if opcode == ir.OP_LIST_DECL {
    VTime name = get(instruction, 1)

    if vm.env_has_local(env, name) {
      return [vm.FLOW_FAIL, env, output]
    }

    VTime value_state = vm.eval_expr(get(instruction, 2), env, output, functions)
    env = get(value_state, 1)
    output = get(value_state, 2)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    VTime value = get(value_state, 0)
    return [vm.FLOW_OK, vm.env_declare_meta(env, name, value, get(value_state, 3), "List"), output]
  }

  if opcode == ir.OP_VTIME_DECL {
    VTime name = get(instruction, 1)

    if vm.env_has_local(env, name) {
      return [vm.FLOW_FAIL, env, output]
    }

    VTime value_state = vm.eval_expr(get(instruction, 2), env, output, functions)
    env = get(value_state, 1)
    output = get(value_state, 2)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    VTime value = get(value_state, 0)
    return [vm.FLOW_OK, vm.env_declare_meta(env, name, value, get(value_state, 3), "VTime"), output]
  }

  if opcode == ir.OP_INFO_ASSIGN {
    VTime type_target = get(instruction, 1)
    VTime level_target = get(instruction, 2)
    VTime source = get(instruction, 3)

    if vm.is_av_str_target(env, type_target) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    if vm.is_av_str_target(env, level_target) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    if vm.env_has(env, source) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    if vm.env_type(env, source) == "VTime" {
      return [vm.FLOW_FAIL, env, output]
    }

    env = vm.env_put(env, type_target, vm.env_type(env, source))
    env = vm.env_put(env, level_target, vm.aggregate_kind(vm.env_kind(env, source)))
    return [vm.FLOW_OK, env, output]
  }

  if opcode == ir.OP_ASSIGN {
    VTime name = get(instruction, 1)
    VTime op = get(instruction, 2)

    if vm.env_has(env, name) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    if vm.target_allows_assignment(env, name, op) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    VTime value_state = vm.eval_expr(get(instruction, 3), env, output, functions)
    env = get(value_state, 1)
    output = get(value_state, 2)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    VTime value = get(value_state, 0)
    VTime current = vm.env_get(env, name)

    if op == "=" {
      VTime coerced_state = vm.coerce_state(value_state, vm.env_type(env, name))
      value = get(coerced_state, 0)
      env = get(coerced_state, 1)
      output = get(coerced_state, 2)
    }

    if vm.kind_allows(vm.env_kind(env, name), get(value_state, 3)) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    return [vm.FLOW_OK, vm.env_put_meta(env, name, vm.apply_assign(current, op, value), vm.env_kind(env, name), vm.env_type(env, name)), output]
  }

  if opcode == ir.OP_EXPR {
    VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    return [vm.FLOW_OK, get(value_state, 1), get(value_state, 2)]
  }

  if opcode == ir.OP_OUT {
    VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)
    env = get(value_state, 1)
    VTime next_output = get(value_state, 2)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    if vm.kind_is_public(get(value_state, 3)) != true {
      add(next_output, "DENIED")
      return [vm.FLOW_OK, env, next_output]
    }

    add(next_output, vm.render_output(get(value_state, 0)))
    return [vm.FLOW_OK, env, next_output]
  }

  if opcode == ir.OP_STOP {
    VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)
    env = get(value_state, 1)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    return [vm.FLOW_STOP, env, vm.add_public_reason(output, value_state, NONE)]
  }

  if opcode == ir.OP_FAIL {
    VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)
    env = get(value_state, 1)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    return [vm.FLOW_FAIL, env, vm.add_public_reason(output, value_state, "FAIL")]
  }

  if opcode == ir.OP_ERR_RETURN {
    VTime message_state = vm.eval_expr(get(instruction, 1), env, output, functions)
    env = get(message_state, 1)
    output = get(message_state, 2)
    if vm.expr_is_ok(message_state) != true {
      return vm.state_from_expr(message_state)
    }
    VTime code_state = vm.eval_expr(get(instruction, 2), env, output, functions)
    env = get(code_state, 1)
    output = get(code_state, 2)
    if vm.expr_is_ok(code_state) != true {
      return vm.state_from_expr(code_state)
    }
    if (vm.kind_is_public(get(message_state, 3)) != true) or (vm.kind_is_public(get(code_state, 3)) != true) {
      add(output, "DENIED")
      return [vm.FLOW_FAIL, env, output]
    }
    add(output, get(message_state, 0))
    return [join(["ERR:", str(get(code_state, 0))], ""), env, output]
  }

  if opcode == ir.OP_BREAK {
    return [vm.FLOW_BREAK, env, output]
  }

  if opcode == ir.OP_CONTINUE {
    return [vm.FLOW_CONTINUE, env, output]
  }

  if opcode == ir.OP_RETURN {
    VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    return [vm.FLOW_RETURN, get(value_state, 1), get(value_state, 2), get(value_state, 0), get(value_state, 3)]
  }

  if opcode == ir.OP_SECRETUP {
    VTime name = get(instruction, 1)

    if vm.env_has(env, name) != true {
      return [vm.FLOW_FAIL, env, output]
    }

    if vm.env_type(env, name) == "VTime" {
      return [vm.FLOW_FAIL, env, output]
    }

    if vm.env_type(env, name) == "List" {
      return [vm.FLOW_FAIL, env, output]
    }

    return [vm.FLOW_OK, vm.env_put_meta(env, name, vm.env_get(env, name), vm.up_kind(vm.env_kind(env, name)), vm.env_type(env, name)), output]
  }

  if opcode == ir.OP_FUNC {
    return [vm.FLOW_OK, env, output]
  }

  if opcode == ir.OP_STATION {
    add(output, "thread scheduler is not connected to the self-hosted VM")
    return [vm.FLOW_FAIL, env, output]
  }

  if opcode == ir.OP_THREAD {
    add(output, "thread body requires the host scheduler")
    return [vm.FLOW_FAIL, env, output]
  }

  if opcode == ir.OP_GO {
    VTime destination = get(instruction, 1)
    VTime guard = get(instruction, 2)
    if ir.expr_opcode(guard) == ir.EXPR_NONE {
      return [vm.FLOW_GO, env, output, destination]
    }

    VTime guard_state = vm.eval_expr(guard, env, output, functions)
    env = get(guard_state, 1)
    output = get(guard_state, 2)
    if vm.expr_is_ok(guard_state) != true {
      return vm.state_from_expr(guard_state)
    }
    if get(guard_state, 0) != true {
      return [vm.FLOW_PARK, env, output, destination]
    }
    return [vm.FLOW_GO, env, output, destination]
  }

  if opcode == ir.OP_IF {
    VTime condition_state = vm.eval_expr(get(instruction, 1), env, output, functions)
    env = get(condition_state, 1)
    output = get(condition_state, 2)

    if vm.expr_is_ok(condition_state) != true {
      return vm.state_from_expr(condition_state)
    }

    if vm.kind_is_public(get(condition_state, 3)) != true {
      add(output, "secret-dependent control flow denied")
      return [vm.FLOW_FAIL, env, output]
    }

    if get(condition_state, 0) {
      VTime state = vm.run_ir_state(get(instruction, 2), vm.env_begin_scope(env), output, functions)
      return vm.state_end_scope(state)
    }

    VTime state = vm.run_ir_state(get(instruction, 3), vm.env_begin_scope(env), output, functions)
    return vm.state_end_scope(state)
  }

  if opcode == ir.OP_WHILE {
    VTime condition = get(instruction, 1)
    VTime limit_state = vm.eval_expr(get(instruction, 2), env, output, functions)
    env = get(limit_state, 1)
    output = get(limit_state, 2)

    if vm.expr_is_ok(limit_state) != true {
      return vm.state_from_expr(limit_state)
    }

    if vm.kind_is_public(get(limit_state, 3)) != true {
      add(output, "secret-dependent control flow denied")
      return [vm.FLOW_FAIL, env, output]
    }

    VTime limit = get(limit_state, 0)
    VTime body = get(instruction, 3)
    VTime limit_body = get(instruction, 4)
    VTime else_body = get(instruction, 5)
    VTime iterations = 0

    if verifier.is_int(limit) != true {
      add(output, "while limit must evaluate to Int")
      return [vm.FLOW_FAIL, env, output]
    }

    if limit < -1 {
      add(output, join(["invalid loop limit `", str(limit), "`"], ""))
      return [vm.FLOW_FAIL, env, output]
    }

    while (true) (-1) {
      VTime condition_state = vm.eval_expr(condition, env, output, functions)
      env = get(condition_state, 1)
      output = get(condition_state, 2)

      if vm.expr_is_ok(condition_state) != true {
        return vm.state_from_expr(condition_state)
      }

      if vm.kind_is_public(get(condition_state, 3)) != true {
        add(output, "secret-dependent control flow denied")
        return [vm.FLOW_FAIL, env, output]
      }

      if get(condition_state, 0) != true {
        if iterations == 0 {
          VTime else_state = vm.run_ir_state(else_body, vm.env_begin_scope(env), output, functions)
          return vm.state_end_scope(else_state)
        }
        break
      }

      if (limit != -1) and (iterations >= limit) {
        VTime limit_result = vm.run_ir_state(limit_body, vm.env_begin_scope(env), output, functions)
        return vm.state_end_scope(limit_result)
      }

      VTime state = vm.run_ir_state(body, vm.env_begin_scope(env), output, functions)
      state = vm.state_end_scope(state)
      env = get(state, 1)
      output = get(state, 2)
      iterations += 1

      if get(state, 0) == vm.FLOW_BREAK {
        return [vm.FLOW_OK, env, output]
      }

      if get(state, 0) == vm.FLOW_CONTINUE {
        continue
      }

      if get(state, 0) != vm.FLOW_OK {
        if get(state, 0) == vm.FLOW_RETURN {
          return [vm.FLOW_RETURN, env, output, get(state, 3), get(state, 4)]
        }

        return [get(state, 0), env, output]
      }
    }

    return [vm.FLOW_OK, env, output]
  }

  if opcode == ir.OP_MATCH {
    VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)
    env = get(value_state, 1)
    output = get(value_state, 2)
    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    if vm.kind_is_public(get(value_state, 3)) != true {
      add(output, "secret-dependent control flow denied")
      return [vm.FLOW_FAIL, env, output]
    }

    VTime value = get(value_state, 0)
    pick(get(instruction, 2)): case_entry {
      VTime matched = false
      pick(get(case_entry, 0)): pattern {
        VTime start_state = vm.eval_expr(get(pattern, 1), env, output, functions)
        env = get(start_state, 1)
        output = get(start_state, 2)
        if vm.expr_is_ok(start_state) != true {
          return vm.state_from_expr(start_state)
        }

        if vm.kind_is_public(get(start_state, 3)) != true {
          add(output, "secret-dependent control flow denied")
          return [vm.FLOW_FAIL, env, output]
        }

        if get(pattern, 0) == parser.MATCH_VALUE {
          matched = value == get(start_state, 0)
        } else {
          if value >= get(start_state, 0) {
            VTime end_state = vm.eval_expr(get(pattern, 2), env, output, functions)
            env = get(end_state, 1)
            output = get(end_state, 2)
            if vm.expr_is_ok(end_state) != true {
              return vm.state_from_expr(end_state)
            }
            if vm.kind_is_public(get(end_state, 3)) != true {
              add(output, "secret-dependent control flow denied")
              return [vm.FLOW_FAIL, env, output]
            }
            matched = value <= get(end_state, 0)
          }
        }

        if matched {
          break
        }
      }

      if matched {
        VTime case_state = vm.run_ir_state(get(case_entry, 1), vm.env_begin_scope(env), output, functions)
        return vm.state_end_scope(case_state)
      }
    }

    VTime default_state = vm.run_ir_state(get(instruction, 3), vm.env_begin_scope(env), output, functions)
    return vm.state_end_scope(default_state)
  }

  if opcode == ir.OP_PICK {
    VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)
    env = get(value_state, 1)
    output = get(value_state, 2)

    if vm.expr_is_ok(value_state) != true {
      return vm.state_from_expr(value_state)
    }

    if vm.kind_is_public(get(value_state, 3)) != true {
      add(output, "secret-dependent control flow denied")
      return [vm.FLOW_FAIL, env, output]
    }

    VTime items = get(value_state, 0)
    VTime item_name = get(instruction, 2)
    VTime body = get(instruction, 3)
    VTime item_index = 0

    pick(items): item {
      VTime item_kind = vm.list_item_kind(get(value_state, 3), item_index)
      item_index += 1
      VTime item_env = vm.env_begin_scope(env)
      item_env = vm.env_declare_meta(item_env, item_name, item, item_kind, "VTime")
      VTime state = vm.run_ir_state(body, item_env, output, functions)
      state = vm.state_end_scope(state)
      env = get(state, 1)
      output = get(state, 2)

      if get(state, 0) == vm.FLOW_CONTINUE {
        continue
      }

      if get(state, 0) == vm.FLOW_BREAK {
        return [vm.FLOW_OK, env, output]
      }

      if get(state, 0) != vm.FLOW_OK {
        if get(state, 0) == vm.FLOW_RETURN {
          return [vm.FLOW_RETURN, env, output, get(state, 3), get(state, 4)]
        }

        return [get(state, 0), env, output]
      }
    }

    return [vm.FLOW_OK, env, output]
  }

  return [vm.FLOW_FAIL, env, output]
}

func anys VTime vm.run_ir_state(anys VTime program, anys VTime env, anys VTime output, anys VTime functions) {
  functions = vm.prepare_function_index(functions)
  pick(program): instruction {
    VTime state = vm.exec_instruction(instruction, env, output, functions)
    env = get(state, 1)
    output = get(state, 2)

    if get(state, 0) != vm.FLOW_OK {
      if (get(state, 0) == vm.FLOW_FAIL) and (len(output) == 0) {
        add(output, join(["vm failure at `", ir.opcode(instruction), "`"], ""))
        state = [get(state, 0), get(state, 1), output]
      }
      return state
    }
  }

  return [vm.FLOW_OK, env, output]
}

func anys VTime vm.load_ir_report(anys VTime program) {
  VTime functions = vm.collect_functions(program)

  if vm.functions_ok(functions) != true {
    return [vm.FLOW_FAIL, ["duplicate function"]]
  }

  return [vm.FLOW_OK, linker.link_image(vm.collect_entry(program), functions)]
}

func anys VTime vm.load_module_ir_report(anys VTime program) {
  VTime functions = vm.collect_functions(program)

  if vm.functions_ok(functions) != true {
    return [vm.FLOW_FAIL, ["duplicate function"]]
  }

  return [vm.FLOW_OK, linker.link_complete_image(vm.collect_entry(program), functions)]
}

func anys VTime vm.loaded_image_is_valid(anys VTime loaded) {
  return verifier.loaded_image_is_valid(loaded)
}

func anys VTime vm.loaded_program(anys VTime loaded) {
  return get(loaded, 1)
}

func anys VTime vm.loaded_functions(anys VTime loaded) {
  return get(loaded, 2)
}

# Threaded VM records: stations are [name, fields, links, env].
# Trains are [name, body, env, station, pc, status, target, frames, pending].
# A frame is [body, pc, scoped].  `pending` is the exact GO instruction that
# parked the train; keeping it separate from the frame lets a nested block be
# resumed without re-entering its parent condition.
func anys VTime vm.program_has_threads(anys VTime program) {
  pick(program): instruction {
    if ir.opcode(instruction) == ir.OP_THREAD {
      return true
    }
  }
  return false
}

func anys VTime vm.thread_entries(anys VTime program) {
  VTime entries = []
  pick(program): instruction {
    if ir.opcode(instruction) == ir.OP_THREAD {
      add(entries, [get(instruction, 1), get(instruction, 2), get(instruction, 3), get(instruction, 4)])
    }
  }
  return entries
}

func anys VTime vm.global_entries(anys VTime program) {
  VTime entries = []
  pick(program): instruction {
    VTime opcode = ir.opcode(instruction)
    if opcode == ir.OP_STATION {
      continue
    }
    if opcode == ir.OP_THREAD {
      continue
    }
    add(entries, instruction)
  }
  return entries
}

func anys VTime vm.declaration_name(anys VTime instruction) {
  if ir.opcode(instruction) == ir.OP_DECL {
    return get(instruction, 2)
  }
  if ir.opcode(instruction) == ir.OP_LIST_DECL {
    return get(instruction, 1)
  }
  if ir.opcode(instruction) == ir.OP_VTIME_DECL {
    return get(instruction, 1)
  }
  return NONE
}

func anys VTime vm.station_index(anys VTime stations, anys VTime name) {
  VTime index = 0
  while (index < len(stations)) (-1) {
    if get(get(stations, index), 0) == name {
      return index
    }
    index += 1
  }
  return NONE
}

func anys VTime vm.station_field_names(anys VTime site) {
  VTime names = []
  pick(get(site, 1)): field_entry {
    VTime name = vm.declaration_name(get(field_entry, 1))
    if name != NONE {
      add(names, name)
    }
  }
  return names
}

func anys VTime vm.detach_station(anys VTime env, anys VTime site) {
  pick(vm.station_field_names(site)): name {
    env = vm.env_without(env, name)
  }
  return env
}

func anys VTime vm.attach_station(anys VTime env, anys VTime site) {
  pick(vm.env_bindings(get(site, 3))): binding {
    # Station ownership is outside a train's lexical block scopes.  Binding
    # the field at depth zero keeps it alive when a `go` resumes inside an
    # if/while/pick frame and that frame later closes its local scope.
    env = vm.env_bind(env, get(binding, 0), get(binding, 1), get(binding, 2), get(binding, 3), get(binding, 4), 0)
  }
  return env
}

func anys VTime vm.find_station(anys VTime stations, anys VTime name) {
  VTime index = vm.station_index(stations, name)
  if index == NONE {
    return NONE
  }
  return get(stations, index)
}

func anys VTime vm.commit_station(anys VTime stations, anys VTime station_name, anys VTime env) {
  VTime station_index = vm.station_index(stations, station_name)
  if station_index == NONE {
    return [vm.FLOW_FAIL, stations]
  }
  VTime site = get(stations, station_index)
  VTime station_env = get(site, 3)
  pick(get(site, 1)): field_entry {
    if get(field_entry, 0) == "write" {
      VTime name = vm.declaration_name(get(field_entry, 1))
      if name != NONE {
        if vm.env_has(env, name) {
          station_env = vm.env_put_meta(station_env, name, vm.env_get(env, name), vm.env_kind(env, name), vm.env_type(env, name))
        }
      }
    }
  }
  set(site, 3, station_env)
  set(stations, station_index, site)
  return [vm.FLOW_OK, stations]
}

func anys VTime vm.build_stations(anys VTime program, anys VTime functions) {
  VTime stations = []
  pick(program): instruction {
    if ir.opcode(instruction) != ir.OP_STATION {
      continue
    }
    VTime station_env = vm.new_env()
    VTime field_output = []
    VTime field_failed = false
    pick(get(instruction, 2)): field_entry {
      VTime field_state = vm.exec_instruction(get(field_entry, 1), station_env, field_output, functions)
      station_env = get(field_state, 1)
      field_output = get(field_state, 2)
      if get(field_state, 0) != vm.FLOW_OK {
        field_failed = true
      }
    }
    if field_failed {
      return [vm.FLOW_FAIL, stations, field_output]
    }
    add(stations, [get(instruction, 1), get(instruction, 2), get(instruction, 3), station_env])
  }
  return [vm.FLOW_OK, stations, []]
}

func anys VTime vm.thread_initial_env(anys VTime globals, anys VTime train_decl, anys VTime inputs, anys VTime arguments, anys VTime functions) {
  VTime global_state = vm.run_ir_state(globals, vm.new_env_with_bound_input(inputs, arguments), [], functions)
  if get(global_state, 0) != vm.FLOW_OK {
    return global_state
  }
  VTime env = get(global_state, 1)
  VTime output = get(global_state, 2)
  pick(get(train_decl, 1)): field {
    VTime field_state = vm.exec_instruction(field, env, output, functions)
    env = get(field_state, 1)
    output = get(field_state, 2)
    if get(field_state, 0) != vm.FLOW_OK {
      return field_state
    }
  }
  return [vm.FLOW_OK, env, output]
}

func anys VTime vm.thread_guard_state(anys VTime train, anys VTime stations, anys VTime functions, anys VTime output) {
  VTime body = get(train, 1)
  VTime pc = get(train, 4)
  VTime instruction = NONE
  if len(train) > 8 {
    instruction = get(train, 8)
  }
  if instruction == NONE {
    instruction = get(body, pc)
  }
  VTime destination = get(instruction, 1)
  VTime destination_station = vm.find_station(stations, destination)
  if destination_station == NONE {
    return [vm.FLOW_FAIL, get(train, 2), output, destination]
  }
  VTime origin_station = vm.find_station(stations, get(train, 3))
  VTime env = get(train, 2)
  if origin_station != NONE {
    env = vm.detach_station(env, origin_station)
  }
  env = vm.attach_station(env, destination_station)
  VTime guard = get(instruction, 2)
  if ir.expr_opcode(guard) == ir.EXPR_NONE {
    return [vm.FLOW_GO, env, output, destination]
  }
  VTime guard_state = vm.eval_expr(guard, env, output, functions)
  if vm.expr_is_ok(guard_state) != true {
    return vm.state_from_expr(guard_state)
  }
  if vm.kind_is_public(get(guard_state, 3)) != true {
    output = get(guard_state, 2)
    add(output, "secret-dependent control flow denied")
    return [vm.FLOW_FAIL, get(guard_state, 1), output, destination]
  }
  if get(guard_state, 0) != true {
    return [vm.FLOW_PARK, env, get(guard_state, 2), destination]
  }
  return [vm.FLOW_GO, env, get(guard_state, 2), destination]
}

func anys VTime vm.thread_move(anys VTime train, anys VTime stations, anys VTime functions, anys VTime output) {
  VTime origin = get(train, 3)
  VTime body = get(train, 1)
  VTime pc = get(train, 4)
  VTime instruction = NONE
  if len(train) > 8 {
    instruction = get(train, 8)
  }
  if instruction == NONE {
    instruction = get(body, pc)
  }
  VTime destination = get(instruction, 1)
  VTime origin_station = vm.find_station(stations, origin)
  VTime destination_station = vm.find_station(stations, destination)
  if (origin_station == NONE) or (destination_station == NONE) {
    return [vm.FLOW_FAIL, train, stations, output]
  }
  if parser.includes_value(get(origin_station, 2), destination) != true {
    return [vm.FLOW_FAIL, train, stations, output]
  }
  VTime guard_state = vm.thread_guard_state(train, stations, functions, output)
  if get(guard_state, 0) == vm.FLOW_FAIL {
    return [vm.FLOW_FAIL, train, stations, get(guard_state, 2)]
  }
  if get(guard_state, 0) == vm.FLOW_PARK {
    VTime parked = train[:]
    VTime parked_env = vm.detach_station(get(parked, 2), origin_station)
    # Guard evaluation temporarily attaches the destination station.  A
    # parked train owns no station view; discard that transient attachment
    # before retaining its continuation.
    parked_env = vm.detach_station(parked_env, destination_station)
    set(parked, 2, parked_env)
    set(parked, 5, "parked")
    set(parked, 6, destination)
    return [vm.FLOW_PARK, parked, stations, get(guard_state, 2)]
  }
  VTime committed = vm.commit_station(stations, origin, get(train, 2))
  if get(committed, 0) != vm.FLOW_OK {
    return [vm.FLOW_FAIL, train, stations, output]
  }
  stations = get(committed, 1)
  VTime moved = train[:]
  VTime moved_env = vm.detach_station(get(guard_state, 1), origin_station)
  moved_env = vm.attach_station(moved_env, destination_station)
  set(moved, 2, moved_env)
  set(moved, 3, destination)
  set(moved, 5, "ready")
  set(moved, 6, NONE)
  if len(moved) > 8 {
    set(moved, 8, NONE)
  }
  return [vm.FLOW_GO, moved, stations, get(guard_state, 2)]
}

# Resolve a MATCH without executing its selected block.  The block is pushed
# as a frame by the thread interpreter so a GO inside it can suspend safely.
func anys VTime vm.thread_match_branch(anys VTime instruction, anys VTime env, anys VTime output, anys VTime functions) {
  VTime value_state = vm.eval_expr(get(instruction, 1), env, output, functions)
  env = get(value_state, 1)
  output = get(value_state, 2)
  if vm.expr_is_ok(value_state) != true {
    return [get(value_state, 4), env, output, NONE]
  }
  if vm.kind_is_public(get(value_state, 3)) != true {
    add(output, "secret-dependent control flow denied")
    return [vm.FLOW_FAIL, env, output, NONE]
  }

  VTime value = get(value_state, 0)
  VTime selected = NONE
  pick(get(instruction, 2)): case_entry {
    if selected != NONE {
      continue
    }
    VTime matched = false
    pick(get(case_entry, 0)): pattern {
      if matched {
        continue
      }
      VTime start_state = vm.eval_expr(get(pattern, 1), env, output, functions)
      env = get(start_state, 1)
      output = get(start_state, 2)
      if vm.expr_is_ok(start_state) != true {
        return [get(start_state, 4), env, output, NONE]
      }
      if vm.kind_is_public(get(start_state, 3)) != true {
        add(output, "secret-dependent control flow denied")
        return [vm.FLOW_FAIL, env, output, NONE]
      }
      if get(pattern, 0) == parser.MATCH_VALUE {
        matched = value == get(start_state, 0)
      } else {
        if value >= get(start_state, 0) {
          VTime end_state = vm.eval_expr(get(pattern, 2), env, output, functions)
          env = get(end_state, 1)
          output = get(end_state, 2)
          if vm.expr_is_ok(end_state) != true {
            return [get(end_state, 4), env, output, NONE]
          }
          if vm.kind_is_public(get(end_state, 3)) != true {
            add(output, "secret-dependent control flow denied")
            return [vm.FLOW_FAIL, env, output, NONE]
          }
          matched = value <= get(end_state, 0)
        }
      }
    }
    if matched {
      selected = get(case_entry, 1)
    }
  }

  if selected == NONE {
    selected = get(instruction, 3)
  }
  return [vm.FLOW_OK, env, output, selected]
}

func anys VTime vm.thread_unwind(anys VTime env, anys VTime frames, anys VTime target_index) {
  while (len(frames) > target_index + 1) (-1) {
    VTime frame = get(frames, len(frames) - 1)
    if ((get(frame, 3) == "BLOCK") and (get(frame, 2))) {
      env = vm.env_end_scope(env)
    }
    pop(frames)
  }
  return [env, frames]
}

func anys VTime vm.thread_run_segment(anys VTime train, anys VTime stations, anys VTime functions, anys VTime output) {
  VTime current = train
  VTime frames = []
  if len(current) > 7 {
    frames = get(current, 7)
  }
  if frames == NONE {
    frames = []
  }
  if len(frames) == 0 {
    add(frames, [get(current, 1), get(current, 4), false, "BLOCK"])
  }

  while (len(frames) > 0) (-1) {
    VTime frame_index = len(frames) - 1
    VTime frame = get(frames, frame_index)
    VTime frame_kind = "BLOCK"
    if (len(frame) > 6) and (get(frame, 6) == "WHILE") {
      frame_kind = "WHILE"
    }
    if (len(frame) > 4) and (get(frame, 4) == "PICK") {
      frame_kind = "PICK"
    }

    if frame_kind == "WHILE" {
      VTime phase = get(frame, 7)
      if phase == "RUN" {
        VTime condition_state = vm.eval_expr(get(frame, 0), get(current, 2), output, functions)
        set(current, 2, get(condition_state, 1))
        output = get(condition_state, 2)
        if vm.expr_is_ok(condition_state) != true {
          return [get(condition_state, 4), current, stations, output]
        }
        if vm.kind_is_public(get(condition_state, 3)) != true {
          add(output, "secret-dependent control flow denied")
          return [vm.FLOW_FAIL, current, stations, output]
        }

        VTime selected = NONE
        VTime next_phase = "DONE"
        if get(condition_state, 0) != true {
          if get(frame, 5) == 0 {
            selected = get(frame, 4)
            next_phase = "HANDLER"
          }
        } else {
          if (get(frame, 1) != -1) and (get(frame, 5) >= get(frame, 1)) {
            selected = get(frame, 3)
            next_phase = "HANDLER"
          } else {
            selected = get(frame, 2)
            next_phase = "BODY"
          }
        }

        if selected == NONE {
          pop(frames)
        } else {
          set(frame, 7, next_phase)
          set(frames, frame_index, frame)
          set(current, 2, vm.env_begin_scope(get(current, 2)))
          add(frames, [selected, 0, true, "BLOCK"])
        }
      } else if phase == "BODY" {
        set(frame, 5, get(frame, 5) + 1)
        set(frame, 7, "RUN")
        set(frames, frame_index, frame)
      } else {
        pop(frames)
      }
    } else if frame_kind == "PICK" {
      VTime pick_phase = get(frame, 5)
      if pick_phase == "RUN" {
        VTime item_index = get(frame, 3)
        if item_index >= len(get(frame, 0)) {
          pop(frames)
        } else {
          VTime item = get(get(frame, 0), item_index)
          set(frame, 3, item_index + 1)
          set(frame, 5, "BODY")
          set(frames, frame_index, frame)
          VTime item_env = vm.env_begin_scope(get(current, 2))
          item_env = vm.env_declare_meta(item_env, get(frame, 1), item, "AV", "VTime")
          set(current, 2, item_env)
          add(frames, [get(frame, 2), 0, true, "BLOCK"])
        }
      } else {
        set(frame, 5, "RUN")
        set(frames, frame_index, frame)
      }
    } else {
      VTime frame_body = get(frame, 0)
      VTime frame_pc = get(frame, 1)

      if frame_pc >= len(frame_body) {
        if get(frame, 2) {
          set(current, 2, vm.env_end_scope(get(current, 2)))
        }
        pop(frames)
      } else {
        VTime instruction = get(frame_body, frame_pc)
        set(frame, 1, frame_pc + 1)
        set(frames, frame_index, frame)
        if len(current) > 7 {
          set(current, 7, frames)
        }

        if ir.opcode(instruction) == ir.OP_GO {
          if len(current) > 8 {
            set(current, 8, instruction)
          }
          return vm.thread_move(current, stations, functions, output)
        }

        VTime handled = false
        if ir.opcode(instruction) == ir.OP_IF {
          VTime condition_state = vm.eval_expr(get(instruction, 1), get(current, 2), output, functions)
          set(current, 2, get(condition_state, 1))
          output = get(condition_state, 2)
          if vm.expr_is_ok(condition_state) != true {
            return [get(condition_state, 4), current, stations, output]
          }
          if vm.kind_is_public(get(condition_state, 3)) != true {
            add(output, "secret-dependent control flow denied")
            return [vm.FLOW_FAIL, current, stations, output]
          }
          VTime branch = get(instruction, 3)
          if get(condition_state, 0) {
            branch = get(instruction, 2)
          }
          set(current, 2, vm.env_begin_scope(get(current, 2)))
          add(frames, [branch, 0, true, "BLOCK"])
          set(current, 7, frames)
          handled = true
        }

        if ir.opcode(instruction) == ir.OP_MATCH {
          VTime match_state = vm.thread_match_branch(instruction, get(current, 2), output, functions)
          set(current, 2, get(match_state, 1))
          output = get(match_state, 2)
          if get(match_state, 0) != vm.FLOW_OK {
            return [get(match_state, 0), current, stations, output]
          }
          set(current, 2, vm.env_begin_scope(get(current, 2)))
          add(frames, [get(match_state, 3), 0, true, "BLOCK"])
          set(current, 7, frames)
          handled = true
        }

        if ir.opcode(instruction) == ir.OP_WHILE {
          VTime limit_state = vm.eval_expr(get(instruction, 2), get(current, 2), output, functions)
          set(current, 2, get(limit_state, 1))
          output = get(limit_state, 2)
          if vm.expr_is_ok(limit_state) != true {
            return [get(limit_state, 4), current, stations, output]
          }
          if vm.kind_is_public(get(limit_state, 3)) != true {
            add(output, "secret-dependent control flow denied")
            return [vm.FLOW_FAIL, current, stations, output]
          }
          if verifier.is_int(get(limit_state, 0)) != true {
            add(output, "while limit must evaluate to Int")
            return [vm.FLOW_FAIL, current, stations, output]
          }
          if get(limit_state, 0) < -1 {
            add(output, join(["invalid loop limit `", str(get(limit_state, 0)), "`"], ""))
            return [vm.FLOW_FAIL, current, stations, output]
          }
          add(frames, [get(instruction, 1), get(limit_state, 0), get(instruction, 3), get(instruction, 4), get(instruction, 5), 0, "WHILE", "RUN"])
          set(current, 7, frames)
          handled = true
        }

        if ir.opcode(instruction) == ir.OP_PICK {
          VTime items_state = vm.eval_expr(get(instruction, 1), get(current, 2), output, functions)
          set(current, 2, get(items_state, 1))
          output = get(items_state, 2)
          if vm.expr_is_ok(items_state) != true {
            return [get(items_state, 4), current, stations, output]
          }
          if vm.kind_is_public(get(items_state, 3)) != true {
            add(output, "secret-dependent control flow denied")
            return [vm.FLOW_FAIL, current, stations, output]
          }
          add(frames, [get(items_state, 0), get(instruction, 2), get(instruction, 3), 0, "PICK", "RUN"])
          set(current, 7, frames)
          handled = true
        }

        if handled != true {
          VTime state = vm.exec_instruction(instruction, get(current, 2), output, functions)
          set(current, 2, get(state, 1))
          output = get(state, 2)
          if (get(state, 0) == vm.FLOW_BREAK) or (get(state, 0) == vm.FLOW_CONTINUE) {
            VTime target_index = NONE
            VTime search_index = len(frames) - 1
            while (search_index >= 0) (-1) {
              VTime candidate = get(frames, search_index)
              VTime candidate_is_loop = false
              if (len(candidate) > 6) and (get(candidate, 6) == "WHILE") {
                candidate_is_loop = true
              }
              if (len(candidate) > 4) and (get(candidate, 4) == "PICK") {
                candidate_is_loop = true
              }
              if candidate_is_loop {
                target_index = search_index
                search_index = -1
              } else {
                search_index -= 1
              }
            }
            if target_index == NONE {
              return [get(state, 0), current, stations, output]
            }
            VTime unwound = vm.thread_unwind(get(current, 2), frames, target_index)
            set(current, 2, get(unwound, 0))
            frames = get(unwound, 1)
            VTime target = get(frames, target_index)
            if get(state, 0) == vm.FLOW_BREAK {
              pop(frames)
            } else {
              if (len(target) > 6) and (get(target, 6) == "WHILE") {
                set(target, 5, get(target, 5) + 1)
              }
              if (len(target) > 6) and (get(target, 6) == "WHILE") {
                set(target, 7, "RUN")
              }
              if (len(target) > 4) and (get(target, 4) == "PICK") {
                set(target, 5, "RUN")
              }
              set(frames, target_index, target)
            }
          } else {
            if get(state, 0) == vm.FLOW_GO {
              return [vm.FLOW_FAIL, current, stations, output]
            }
            if get(state, 0) != vm.FLOW_OK {
              return [get(state, 0), current, stations, output]
            }
          }
          set(current, 4, get(current, 4) + 1)
        }
      }
    }
  }
  VTime committed = vm.commit_station(stations, get(current, 3), get(current, 2))
  if get(committed, 0) != vm.FLOW_OK {
    return [vm.FLOW_FAIL, current, stations, output]
  }
  stations = get(committed, 1)
  set(current, 5, "done")
  return [vm.FLOW_OK, current, stations, output]
}

func anys VTime vm.run_threaded_scheduler(anys VTime loaded, anys VTime inputs, anys VTime arguments) {
  VTime program = vm.loaded_program(loaded)
  VTime functions = vm.loaded_functions(loaded)
  VTime station_state = vm.build_stations(program, functions)
  if get(station_state, 0) != vm.FLOW_OK {
    return [get(station_state, 0), get(station_state, 2)]
  }
  VTime stations = get(station_state, 1)
  VTime globals = vm.global_entries(program)
  VTime output = []

  VTime main_state = vm.thread_initial_env(globals, [[], [], NONE], inputs, arguments, functions)
  if get(main_state, 0) != vm.FLOW_OK {
    return [get(main_state, 0), get(main_state, 2)]
  }
  VTime main_env = get(main_state, 1)
  output = get(main_state, 2)
  if vm.func_has(functions, "std::main") {
    VTime result = vm.call_func("std::main", [], main_env, output, functions)
    output = get(result, 2)
    if get(result, 4) != vm.FLOW_OK {
      return [get(result, 4), output]
    }
  }

  VTime trains = []
  VTime thread_index = 0
  VTime threads = vm.thread_entries(program)
  while (thread_index < len(threads)) (-1) {
    VTime train_decl = get(threads, thread_index)
    VTime env_state = vm.thread_initial_env(globals, train_decl, inputs, arguments, functions)
    if get(env_state, 0) != vm.FLOW_OK {
      return [get(env_state, 0), get(env_state, 2)]
    }
    VTime start = get(train_decl, 2)
    VTime start_site = vm.find_station(stations, start)
    if start_site == NONE {
      return [vm.FLOW_FAIL, ["unknown start station"]]
    }
    VTime train_env = vm.attach_station(get(env_state, 1), start_site)
    add(trains, [get(train_decl, 0), get(train_decl, 3), train_env, start, 0, "ready", NONE, [], NONE])
    output = get(env_state, 2)
    thread_index += 1
  }

  VTime progress = true
  while (progress) (-1) {
    progress = false
    VTime index = 0
    while (index < len(trains)) (-1) {
      VTime train = get(trains, index)
      VTime status = get(train, 5)
      if (status == "done") or (status == "failed") {
        index += 1
        continue
      }
      VTime state = NONE
      if status == "parked" {
        state = vm.thread_move(train, stations, functions, output)
      } else {
        state = vm.thread_run_segment(train, stations, functions, output)
      }
      train = get(state, 1)
      stations = get(state, 2)
      output = get(state, 3)
      if get(state, 0) == vm.FLOW_FAIL {
        set(train, 5, "failed")
        add(output, "thread body failed")
      } else if get(state, 0) == vm.FLOW_PARK {
        # No state changed: leave the scheduler loop when every remaining
        # train is waiting on an unchanged destination station.
        progress = false
      } else {
        progress = true
      }
      set(trains, index, train)
      index += 1
    }
  }

  VTime index = 0
  while (index < len(trains)) (-1) {
    VTime status = get(get(trains, index), 5)
    if status == "parked" {
      add(output, "thread trains parked")
      return [vm.FLOW_FAIL, output]
    }
    if status == "failed" {
      return [vm.FLOW_FAIL, output]
    }
    index += 1
  }
  return [vm.FLOW_OK, output]
}

func anys VTime vm.run_loaded(anys VTime loaded) {
  return get(vm.run_loaded_report(loaded), 1)
}

func anys VTime vm.run_loaded_report(anys VTime loaded) {
  vm.decorator_reset()
  if vm.loaded_image_is_valid(loaded) != true {
    return [vm.FLOW_FAIL, ["invalid loaded image"]]
  }

  VTime functions = vm.loaded_functions(loaded)

  if vm.functions_ok(functions) != true {
    return [vm.FLOW_FAIL, ["vm failure: duplicate function table"]]
  }

  if vm.program_has_threads(vm.loaded_program(loaded)) {
    return vm.run_threaded_scheduler(loaded, [], [])
  }
  VTime state = vm.run_ir_state(vm.loaded_program(loaded), vm.new_env(), [], functions)
  return [get(state, 0), get(state, 2)]
}

func anys VTime vm.run_loaded_with_input(anys VTime loaded, anys VTime inputs) {
  return get(vm.run_loaded_with_input_report(loaded, inputs), 1)
}

func anys VTime vm.run_loaded_with_input_report(anys VTime loaded, anys VTime inputs) {
  vm.decorator_reset()
  if vm.loaded_image_is_valid(loaded) != true {
    return [vm.FLOW_FAIL, ["invalid loaded image"]]
  }

  VTime functions = vm.loaded_functions(loaded)

  if vm.functions_ok(functions) != true {
    return [vm.FLOW_FAIL, ["vm failure: duplicate function table"]]
  }

  if vm.program_has_threads(vm.loaded_program(loaded)) {
    return vm.run_threaded_scheduler(loaded, inputs, [])
  }
  VTime state = vm.run_ir_state(vm.loaded_program(loaded), vm.new_env_with_input(inputs), [], functions)
  return [get(state, 0), get(state, 2)]
}

func anys VTime vm.run_loaded_with_bound_input_report(anys VTime loaded, anys VTime inputs, anys VTime input_arguments) {
  vm.decorator_reset()
  if vm.loaded_image_is_valid(loaded) != true {
    return [vm.FLOW_FAIL, ["invalid loaded image"]]
  }

  VTime functions = vm.loaded_functions(loaded)

  if vm.functions_ok(functions) != true {
    return [vm.FLOW_FAIL, ["vm failure: duplicate function table"]]
  }

  if vm.program_has_threads(vm.loaded_program(loaded)) {
    return vm.run_threaded_scheduler(loaded, inputs, input_arguments)
  }
  VTime state = vm.run_ir_state(vm.loaded_program(loaded), vm.new_env_with_bound_input(inputs, input_arguments), [], functions)
  return [get(state, 0), get(state, 2)]
}

func anys VTime vm.run_ir(anys VTime program) {
  VTime loaded = vm.load_ir_report(program)

  if get(loaded, 0) != vm.FLOW_OK {
    return []
  }

  return vm.run_loaded(get(loaded, 1))
}

func anys VTime vm.run_ir_report(anys VTime program) {
  VTime loaded = vm.load_ir_report(program)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return vm.run_loaded_report(get(loaded, 1))
}

func anys VTime vm.run_ir_with_input(anys VTime program, anys VTime inputs) {
  VTime loaded = vm.load_ir_report(program)

  if get(loaded, 0) != vm.FLOW_OK {
    return []
  }

  return vm.run_loaded_with_input(get(loaded, 1), inputs)
}

func anys VTime vm.run_ir_with_input_report(anys VTime program, anys VTime inputs) {
  VTime loaded = vm.load_ir_report(program)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return vm.run_loaded_with_input_report(get(loaded, 1), inputs)
}

func anys VTime vm.run_source(anys VTime source) {
  return vm.run_ir(ir.compile_source(source))
}

func anys VTime vm.run_source_report(anys VTime source) {
  return vm.run_ir_report(ir.compile_source(source))
}

func anys VTime vm.run_source_with_input(anys VTime source, anys VTime inputs) {
  return vm.run_ir_with_input(ir.compile_source(source), inputs)
}

func anys VTime vm.run_source_with_input_report(anys VTime source, anys VTime inputs) {
  return vm.run_ir_with_input_report(ir.compile_source(source), inputs)
}

# Dict metadata: [DICT_KIND, key -> [type, kind], aggregate kind, key kind].
func anys VTime vm.call_dictionary(anys VTime name, anys VTime arg_exprs, anys VTime env, anys VTime output, anys VTime functions) {
  VTime state = vm.eval_arg_values(arg_exprs, env, output, functions)
  VTime args = get(state, 0)
  env = get(state, 1)
  output = get(state, 2)
  VTime kinds = get(state, 3)
  if get(state, 4) != vm.FLOW_OK {
    return vm.expr_flow(get(state, 4), env, output)
  }
  if name == "dict_new" {
    VTime descriptors = get(args, 0)
    VTime descriptor_kinds = get(kinds, 0)
    VTime public_entries = []
    VTime metadata = dict_new([])
    VTime aggregate = "AV"
    VTime key_kind = "AV"
    VTime cursor = 0
    pick(descriptors): entry {
      VTime entry_kind = vm.list_item_kind(descriptor_kinds, cursor)
      VTime value_kind = vm.list_item_kind(entry_kind, 3)
      VTime protection = get(entry, 2)
      if vm.kind_allows(protection, value_kind) == false {
        return vm.expr_flow(vm.FLOW_FAIL, env, output)
      }
      key_kind = vm.max_kind(key_kind, vm.list_item_kind(entry_kind, 0))
      aggregate = vm.max_kind(aggregate, protection)
      add(public_entries, [get(entry, 0), get(entry, 1), "AV", get(entry, 3)])
      keypl(metadata, get(entry, 0), [get(entry, 1), protection])
      cursor += 1
    }
    return vm.expr_ok(dict_new(public_entries), env, output, [vm.KIND_DICT, metadata, vm.max_kind(aggregate, key_kind), key_kind])
  }
  if name == "dict_index_named" {
    VTime target = get(args, 0)
    VTime target_kind = get(kinds, 0)
    VTime key = get(args, 1)
    VTime key_kind = get(kinds, 1)
    if get(target_kind, 0) != vm.KIND_DICT {
      if vm.env_has(env, key) == false {
        return vm.expr_flow(vm.FLOW_FAIL, env, output)
      }
      key_kind = vm.env_kind(env, key)
      key = vm.env_get(env, key)
    }
    return vm.expr_ok(get(target, key), env, output, vm.max_kind(vm.list_item_kind(target_kind, key), key_kind))
  }
  VTime target_expr = get(arg_exprs, 0)
  if ir.expr_opcode(target_expr) != ir.EXPR_LOAD {
    return vm.expr_flow(vm.FLOW_FAIL, env, output)
  }
  VTime target_name = ir.expr_value(target_expr)
  VTime target = get(args, 0)
  VTime target_kind = get(kinds, 0)
  if get(target_kind, 0) != vm.KIND_DICT {
    return vm.expr_flow(vm.FLOW_FAIL, env, output)
  }
  if name == "lock" {
    lock(target)
  } else if name == "unlock" {
    unlock(target)
  } else if name == "lockIt" {
    lockIt(target, get(args, 1))
  } else if name == "unlockIt" {
    unlockIt(target, get(args, 1))
  } else {
    VTime key = get(args, 1)
    VTime value = get(args, 2)
    VTime value_kind = get(kinds, 2)
    VTime metadata = get(target_kind, 1)
    VTime entry = get(metadata, key)
    if entry != NONE {
      if vm.kind_allows(get(entry, 1), value_kind) == false {
        return vm.expr_flow(vm.FLOW_FAIL, env, output)
      }
    }
    if name == "reserve" {
      reserve(target, key, value)
    } else {
      keypl(target, key, value)
    }
    if entry == NONE {
      keypl(metadata, key, ["VTime", value_kind])
    }
    VTime key_kind = vm.max_kind(get(target_kind, 3), get(kinds, 1))
    target_kind = [vm.KIND_DICT, metadata, vm.max_kind(get(target_kind, 2), vm.max_kind(value_kind, key_kind)), key_kind]
  }
  env = vm.env_put_meta(env, target_name, target, target_kind, vm.env_type(env, target_name))
  return vm.expr_ok(NONE, env, output, "AV")
}
