# Lowering for explicit raw-memory lifetime attributes.

AVInt rawlower.next_id = 0
List rawlower.decorator_defs = []
VTime rawlower.decorator_step_state = NONE

func anys VTime rawlower.ok(anys VTime value) {
  return [true, value]
}

func anys VTime rawlower.fail(anys VTime message, anys VTime node) {
  return [false, message, node]
}

func anys VTime rawlower.includes(anys VTime values, anys VTime requested) {
  pick(values): value {
    if value == requested {
      return true
    }
  }
  return false
}

func anys VTime rawlower.decorator_is_excluded(anys VTime exclusions, anys VTime library, anys VTime name) {
  pick(exclusions): exclusion {
    if (get(exclusion, 0) == library) and (get(exclusion, 1) == name) {
      return true
    }
  }
  return false
}

func anys VTime rawlower.unique(anys VTime prefix) {
  VTime id = rawlower.next_id
  rawlower.next_id += 1
  return join([prefix, str(id)], "")
}

func anys VTime rawlower.policy_expr(anys VTime attributes) {
  VTime values = []
  pick(attributes): attribute {
    add(values, [parser.EXPR_STR, attribute])
  }
  return [parser.EXPR_LIST, values]
}

func anys VTime rawlower.call_expr(anys VTime name, anys VTime args) {
  return [parser.EXPR_CALL, name, args]
}

func anys VTime rawlower.call_statement(anys VTime name, anys VTime args) {
  return [parser.NODE_EXPR, rawlower.call_expr(name, args)]
}

func anys VTime rawlower.enter_statement(anys VTime attributes) {
  return rawlower.call_statement("raw_scope_enter", [rawlower.policy_expr(attributes)])
}

func anys VTime rawlower.exit_statement() {
  return rawlower.call_statement("raw_scope_exit", [])
}

func anys VTime rawlower.leave_expr(anys VTime value) {
  return rawlower.call_expr("raw_scope_leave", [value])
}

func anys VTime rawlower.append_all(anys VTime target, anys VTime values) {
  pick(values): value {
    add(target, value)
  }
  return target
}

func anys VTime rawlower.with_source(anys VTime node, anys VTime original) {
  VTime source = parser.node_source_payload(original)
  if source != NONE {
    add(node, parser.SOURCE_AT)
    add(node, source)
  }
  return node
}

func anys VTime rawlower.block_has_attribute(anys VTime statements) {
  pick(statements): statement {
    if parser.node_kind(statement) == parser.NODE_DECORATOR {
      return true
    }
    if rawlower.statement_has_attribute(statement) {
      return true
    }
  }
  return false
}

func anys VTime rawlower.statement_has_attribute(anys VTime statement) {
  VTime kind = parser.node_kind(statement)
  if kind == parser.NODE_ATTRIBUTED {
    return true
  }
  if kind == parser.NODE_FUNC {
    return rawlower.block_has_attribute(get(statement, 3))
  }
  if kind == parser.NODE_CLASS {
    pick(get(statement, 5)): entry {
      if rawlower.block_has_attribute(get(get(entry, 1), 3)) {
        return true
      }
    }
    return false
  }
  if kind == parser.NODE_IF {
    return (rawlower.block_has_attribute(get(statement, 2))) or (rawlower.block_has_attribute(get(statement, 3)))
  }
  if kind == parser.NODE_WHILE {
    if rawlower.block_has_attribute(get(statement, 3)) {
      return true
    }
    if rawlower.block_has_attribute(get(statement, 4)) {
      return true
    }
    return rawlower.block_has_attribute(get(statement, 5))
  }
  if kind == parser.NODE_MATCH {
    pick(get(statement, 2)): case_entry {
      if rawlower.block_has_attribute(get(case_entry, 1)) {
        return true
      }
    }
    return rawlower.block_has_attribute(get(statement, 3))
  }
  if kind == parser.NODE_PICK {
    return rawlower.block_has_attribute(get(statement, 3))
  }
  return false
}

func anys VTime rawlower.internal_name(anys VTime name) {
  VTime qualified = split(name, "::")
  if len(qualified) > 1 {
    return rawlower.internal_name(get(qualified, len(qualified) - 1))
  }
  if name == "raw_malloc" {
    return true
  }
  if name == "raw_realloc" {
    return true
  }
  if name == "raw_load" {
    return true
  }
  if name == "raw_mark" {
    return true
  }
  if name == "raw_free" {
    return true
  }
  if name == "raw_where" {
    return true
  }
  if name == "raw_read" {
    return true
  }
  if name == "raw_write" {
    return true
  }
  if name == "raw_write_le" {
    return true
  }
  if name == "raw_call" {
    return true
  }
  if name == "raw_scope_enter" {
    return true
  }
  if name == "raw_scope_exit" {
    return true
  }
  if name == "raw_scope_leave" {
    return true
  }
  if name == "__decorator_begin" {
    return true
  }
  if name == "__decorator_step" {
    return true
  }
  if name == "__decorator_done" {
    return true
  }
  if name == "__decorator_result" {
    return true
  }
  if name == "__decorator_end" {
    return true
  }
  return false
}

func anys VTime rawlower.reserved_name(anys VTime name) {
  VTime parts = split(name, ".")
  return get(parts, 0) == "aplraw"
}

func anys VTime rawlower.expr_has_internal(anys VTime expression) {
  if expression == NONE {
    return false
  }
  VTime kind = parser.expr_kind(expression)
  if kind == parser.EXPR_CALL {
    if rawlower.internal_name(get(expression, 1)) {
      return true
    }
    pick(get(expression, 2)): arg {
      if rawlower.expr_has_internal(arg) {
        return true
      }
    }
    return false
  }
  if kind == parser.EXPR_UNARY {
    return rawlower.expr_has_internal(get(expression, 2))
  }
  if kind == parser.EXPR_BINARY {
    return (rawlower.expr_has_internal(get(expression, 2))) or (rawlower.expr_has_internal(get(expression, 3)))
  }
  if kind == parser.EXPR_LIST {
    pick(get(expression, 1)): item {
      if rawlower.expr_has_internal(item) {
        return true
      }
    }
    return false
  }
  if kind == parser.EXPR_INDEX {
    return (rawlower.expr_has_internal(get(expression, 1))) or (rawlower.expr_has_internal(get(expression, 2)))
  }
  if kind == parser.EXPR_SLICE {
    if rawlower.expr_has_internal(get(expression, 1)) {
      return true
    }
    if rawlower.expr_has_internal(get(expression, 2)) {
      return true
    }
    if rawlower.expr_has_internal(get(expression, 3)) {
      return true
    }
    return rawlower.expr_has_internal(get(expression, 4))
  }
  if kind == parser.EXPR_TAG {
    return rawlower.expr_has_internal(get(expression, 1))
  }
  return false
}

func anys VTime rawlower.validate_block(anys VTime statements, anys VTime allow_internal) {
  pick(statements): statement {
    VTime state = rawlower.validate_statement(statement, allow_internal)
    if get(state, 0) != true {
      return state
    }
  }
  return rawlower.ok(statements)
}

func anys VTime rawlower.validate_expr(anys VTime expression, anys VTime allow_internal, anys VTime node) {
  if allow_internal {
    return rawlower.ok(node)
  }
  if rawlower.expr_has_internal(expression) {
    return rawlower.fail("raw-memory runtime intrinsics are not source-callable", node)
  }
  return rawlower.ok(node)
}

func anys VTime rawlower.validate_statement(anys VTime statement, anys VTime allow_internal) {
  VTime kind = parser.node_kind(statement)
  if kind == parser.NODE_ATTRIBUTED {
    return rawlower.validate_statement(get(statement, 2), allow_internal)
  }
  if kind == parser.NODE_FUNC {
    if rawlower.reserved_name(get(statement, 1)) {
      return rawlower.fail("names under aplraw.* are reserved for compiler lowering", statement)
    }
    pick(get(statement, 2)): parameter {
      if rawlower.reserved_name(parameter) {
        return rawlower.fail("names under aplraw.* are reserved for compiler lowering", statement)
      }
    }
    VTime body_allow = get(statement, 1) == "vm.call_builtin"
    return rawlower.validate_block(get(statement, 3), body_allow)
  }
  if kind == parser.NODE_CLASS {
    pick(get(statement, 4)): field {
      VTime field_kind = parser.node_kind(field)
      VTime value_index = 2
      if field_kind == parser.NODE_DECL {
        value_index = 3
      }
      VTime field_state = rawlower.validate_expr(get(field, value_index), false, field)
      if get(field_state, 0) != true {
        return field_state
      }
    }
    pick(get(statement, 5)): entry {
      VTime method = get(entry, 1)
      VTime method_state = rawlower.validate_block(get(method, 3), false)
      if get(method_state, 0) != true {
        return method_state
      }
    }
    return rawlower.ok(statement)
  }
  if kind == parser.NODE_IF {
    VTime state = rawlower.validate_expr(get(statement, 1), allow_internal, statement)
    if get(state, 0) != true {
      return state
    }
    state = rawlower.validate_block(get(statement, 2), allow_internal)
    if get(state, 0) != true {
      return state
    }
    return rawlower.validate_block(get(statement, 3), allow_internal)
  }
  if kind == parser.NODE_WHILE {
    VTime state = rawlower.validate_expr(get(statement, 1), allow_internal, statement)
    if get(state, 0) != true {
      return state
    }
    state = rawlower.validate_expr(get(statement, 2), allow_internal, statement)
    if get(state, 0) != true {
      return state
    }
    state = rawlower.validate_block(get(statement, 3), allow_internal)
    if get(state, 0) != true {
      return state
    }
    state = rawlower.validate_block(get(statement, 4), allow_internal)
    if get(state, 0) != true {
      return state
    }
    return rawlower.validate_block(get(statement, 5), allow_internal)
  }
  if kind == parser.NODE_MATCH {
    VTime state = rawlower.validate_expr(get(statement, 1), allow_internal, statement)
    if get(state, 0) != true {
      return state
    }
    pick(get(statement, 2)): case_entry {
      pick(get(case_entry, 0)): pattern {
        if rawlower.expr_has_internal(get(pattern, 1)) {
          return rawlower.fail("raw-memory runtime intrinsics are not source-callable", statement)
        }
        if len(pattern) > 2 {
          if rawlower.expr_has_internal(get(pattern, 2)) {
            return rawlower.fail("raw-memory runtime intrinsics are not source-callable", statement)
          }
        }
      }
      state = rawlower.validate_block(get(case_entry, 1), allow_internal)
      if get(state, 0) != true {
        return state
      }
    }
    return rawlower.validate_block(get(statement, 3), allow_internal)
  }
  if kind == parser.NODE_PICK {
    VTime state = rawlower.validate_expr(get(statement, 1), allow_internal, statement)
    if get(state, 0) != true {
      return state
    }
    return rawlower.validate_block(get(statement, 3), allow_internal)
  }

  VTime expression = NONE
  if kind == parser.NODE_DECL {
    expression = get(statement, 3)
  }
  if kind == parser.NODE_LIST_DECL {
    expression = get(statement, 2)
  }
  if kind == parser.NODE_VTIME_DECL {
    expression = get(statement, 2)
  }
  if kind == parser.NODE_CLASS_INSTANCE {
    expression = get(statement, 3)
  }
  if kind == parser.NODE_ASSIGN {
    expression = get(statement, 3)
  }
  if kind == parser.NODE_EXPR {
    expression = get(statement, 1)
  }
  if kind == parser.NODE_OUT {
    expression = get(statement, 1)
  }
  if kind == parser.NODE_RETURN {
    expression = get(statement, 1)
  }
  if kind == parser.NODE_FAIL {
    expression = get(statement, 1)
  }
  if kind == parser.NODE_STOP {
    expression = get(statement, 1)
  }
  VTime declared_name = NONE
  if kind == parser.NODE_DECL {
    declared_name = get(statement, 2)
  }
  if kind == parser.NODE_LIST_DECL {
    declared_name = get(statement, 1)
  }
  if kind == parser.NODE_VTIME_DECL {
    declared_name = get(statement, 1)
  }
  if kind == parser.NODE_CLASS_INSTANCE {
    declared_name = get(statement, 2)
  }
  if declared_name != NONE {
    if rawlower.reserved_name(declared_name) {
      return rawlower.fail("names under aplraw.* are reserved for compiler lowering", statement)
    }
  }
  if expression != NONE {
    return rawlower.validate_expr(expression, allow_internal, statement)
  }
  if kind == parser.NODE_ERR {
    if rawlower.expr_has_internal(get(statement, 1)) {
      return rawlower.fail("raw-memory runtime intrinsics are not source-callable", statement)
    }
    if rawlower.expr_has_internal(get(statement, 2)) {
      return rawlower.fail("raw-memory runtime intrinsics are not source-callable", statement)
    }
  }
  return rawlower.ok(statement)
}

func anys VTime rawlower.inject_return_exit(anys VTime statements) {
  VTime result = []

  pick(statements): statement {
    VTime kind = parser.node_kind(statement)

    if kind == parser.NODE_RETURN {
      add(result, rawlower.with_source([parser.NODE_RETURN, rawlower.leave_expr(get(statement, 1))], statement))
      continue
    }

    if kind == parser.NODE_IF {
      add(result, rawlower.with_source([kind, get(statement, 1), rawlower.inject_return_exit(get(statement, 2)), rawlower.inject_return_exit(get(statement, 3))], statement))
      continue
    }

    if kind == parser.NODE_WHILE {
      add(result, rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.inject_return_exit(get(statement, 3)), rawlower.inject_return_exit(get(statement, 4)), rawlower.inject_return_exit(get(statement, 5))], statement))
      continue
    }

    if kind == parser.NODE_MATCH {
      VTime cases = []
      pick(get(statement, 2)): case_entry {
        add(cases, [get(case_entry, 0), rawlower.inject_return_exit(get(case_entry, 1))])
      }
      add(result, rawlower.with_source([kind, get(statement, 1), cases, rawlower.inject_return_exit(get(statement, 3))], statement))
      continue
    }

    if kind == parser.NODE_PICK {
      add(result, rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.inject_return_exit(get(statement, 3))], statement))
      continue
    }

    add(result, statement)
  }

  return result
}

func anys VTime rawlower.is_pointer_constructor(anys VTime name) {
  if name == "memory::malloc" {
    return true
  }
  if name == "memory.malloc" {
    return true
  }
  if name == "memory::load" {
    return true
  }
  if name == "memory.load" {
    return true
  }
  if name == "raw_malloc" {
    return true
  }
  return name == "raw_load"
}

func anys VTime rawlower.expr_is_scoped_pointer(anys VTime expression, anys VTime pointers) {
  if expression == NONE {
    return false
  }
  VTime kind = parser.expr_kind(expression)
  if kind == parser.EXPR_VAR {
    return rawlower.includes(pointers, get(expression, 1))
  }
  if kind == parser.EXPR_CALL {
    if rawlower.is_pointer_constructor(get(expression, 1)) {
      return true
    }
    VTime name = get(expression, 1)
    if (name == "memory::where") or (name == "memory.where") {
      VTime args = get(expression, 2)
      if len(args) == 2 {
        VTime selector = get(args, 1)
        if parser.expr_kind(selector) == parser.EXPR_INT {
          if get(selector, 1) == 3 {
            return rawlower.expr_is_scoped_pointer(get(args, 0), pointers)
          }
        }
      }
    }
  }
  return false
}

func anys VTime rawlower.marked_escape(anys VTime statements, anys VTime pointers) {
  pick(statements): statement {
    VTime kind = parser.node_kind(statement)
    if kind == parser.NODE_RETURN {
      if rawlower.expr_is_scoped_pointer(get(statement, 1), pointers) {
        return rawlower.fail("@marked memory cannot escape through return", statement)
      }
      continue
    }

    VTime declared_name = NONE
    VTime value = NONE
    if kind == parser.NODE_VTIME_DECL {
      declared_name = get(statement, 1)
      value = get(statement, 2)
    }
    if kind == parser.NODE_CLASS_INSTANCE {
      declared_name = get(statement, 2)
      value = get(statement, 3)
    }
    if kind == parser.NODE_ASSIGN {
      declared_name = get(statement, 1)
      value = get(statement, 3)
    }
    if declared_name != NONE {
      if rawlower.expr_is_scoped_pointer(value, pointers) {
        if rawlower.includes(pointers, declared_name) != true {
          add(pointers, declared_name)
        }
      }
    }

    if kind == parser.NODE_IF {
      VTime state = rawlower.marked_escape(get(statement, 2), pointers[:])
      if get(state, 0) != true {
        return state
      }
      state = rawlower.marked_escape(get(statement, 3), pointers[:])
      if get(state, 0) != true {
        return state
      }
    }
    if kind == parser.NODE_WHILE {
      VTime state = rawlower.marked_escape(get(statement, 3), pointers[:])
      if get(state, 0) != true {
        return state
      }
      state = rawlower.marked_escape(get(statement, 4), pointers[:])
      if get(state, 0) != true {
        return state
      }
      state = rawlower.marked_escape(get(statement, 5), pointers[:])
      if get(state, 0) != true {
        return state
      }
    }
    if kind == parser.NODE_MATCH {
      pick(get(statement, 2)): case_entry {
        VTime state = rawlower.marked_escape(get(case_entry, 1), pointers[:])
        if get(state, 0) != true {
          return state
        }
      }
      VTime state = rawlower.marked_escape(get(statement, 3), pointers[:])
      if get(state, 0) != true {
        return state
      }
    }
    if kind == parser.NODE_PICK {
      VTime state = rawlower.marked_escape(get(statement, 3), pointers[:])
      if get(state, 0) != true {
        return state
      }
    }
  }
  return rawlower.ok(pointers)
}

func anys VTime rawlower.lower_ordinary(anys VTime statement, anys VTime includes) {
  VTime kind = parser.node_kind(statement)

  if rawlower.statement_has_attribute(statement) != true {
    return rawlower.ok([statement])
  }

  if kind == parser.NODE_FUNC {
    VTime body = rawlower.lower_block(get(statement, 3), includes)
    if get(body, 0) != true {
      return body
    }
    return rawlower.ok([[kind, get(statement, 1), get(statement, 2), get(body, 1)]])
  }

  if kind == parser.NODE_IF {
    VTime body = rawlower.lower_block(get(statement, 2), includes)
    if get(body, 0) != true {
      return body
    }
    VTime else_body = rawlower.lower_block(get(statement, 3), includes)
    if get(else_body, 0) != true {
      return else_body
    }
    return rawlower.ok([[kind, get(statement, 1), get(body, 1), get(else_body, 1)]])
  }

  if kind == parser.NODE_WHILE {
    VTime body = rawlower.lower_block(get(statement, 3), includes)
    if get(body, 0) != true {
      return body
    }
    VTime limit_body = rawlower.lower_block(get(statement, 4), includes)
    if get(limit_body, 0) != true {
      return limit_body
    }
    VTime else_body = rawlower.lower_block(get(statement, 5), includes)
    if get(else_body, 0) != true {
      return else_body
    }
    return rawlower.ok([[kind, get(statement, 1), get(statement, 2), get(body, 1), get(limit_body, 1), get(else_body, 1)]])
  }

  if kind == parser.NODE_MATCH {
    VTime cases = []
    pick(get(statement, 2)): case_entry {
      VTime case_body = rawlower.lower_block(get(case_entry, 1), includes)
      if get(case_body, 0) != true {
        return case_body
      }
      add(cases, [get(case_entry, 0), get(case_body, 1)])
    }
    VTime default_body = rawlower.lower_block(get(statement, 3), includes)
    if get(default_body, 0) != true {
      return default_body
    }
    return rawlower.ok([[kind, get(statement, 1), cases, get(default_body, 1)]])
  }

  if kind == parser.NODE_PICK {
    VTime body = rawlower.lower_block(get(statement, 3), includes)
    if get(body, 0) != true {
      return body
    }
    return rawlower.ok([[kind, get(statement, 1), get(statement, 2), get(body, 1)]])
  }

  if kind == parser.NODE_CLASS {
    VTime methods = []
    pick(get(statement, 5)): entry {
      VTime method = get(entry, 1)
      VTime body = rawlower.lower_block(get(method, 3), includes)
      if get(body, 0) != true {
        return body
      }
      add(methods, [get(entry, 0), [parser.NODE_FUNC, get(method, 1), get(method, 2), get(body, 1)]])
    }
    return rawlower.ok([[kind, get(statement, 1), get(statement, 2), get(statement, 3), get(statement, 4), methods]])
  }

  return rawlower.ok([statement])
}

func anys VTime rawlower.lower_memory_attributed(anys VTime attributes, anys VTime target, anys VTime includes) {
  if rawlower.includes(includes, "raw_memory") != true {
    return rawlower.fail("memory attributes require include >> raw_memory", target)
  }

  if rawlower.includes(attributes, "marked") {
    VTime target_kind = parser.node_kind(target)
    VTime escape = NONE
    if target_kind == parser.NODE_FUNC {
      escape = rawlower.marked_escape(get(target, 3), [])
    } else {
      escape = rawlower.marked_escape(get(target, 3), [])
    }
    if get(escape, 0) != true {
      return escape
    }
  }

  VTime lowered = rawlower.lower_ordinary(target, includes)
  if get(lowered, 0) != true {
    return lowered
  }
  VTime ordinary = get(get(lowered, 1), 0)
  VTime kind = parser.node_kind(ordinary)

  if kind == parser.NODE_FUNC {
    VTime original_name = get(ordinary, 1)
    VTime inner_name = NONE
    if original_name == "std::main" {
      inner_name = rawlower.unique("aplraw.main.n")
    } else {
      inner_name = rawlower.unique("aplraw.scope.n")
    }
    VTime result_name = rawlower.unique("aplraw.result.n")
    VTime params = get(ordinary, 2)
    VTime call_args = []
    pick(params): param {
      add(call_args, [parser.EXPR_VAR, param])
    }

    VTime wrapper = [rawlower.enter_statement(attributes)]
    VTime call = rawlower.call_expr(inner_name, call_args)
    if original_name == "std::main" {
      add(wrapper, [parser.NODE_DECL, "AVInt", result_name, call])
    } else {
      add(wrapper, [parser.NODE_VTIME_DECL, result_name, call])
    }
    add(wrapper, rawlower.exit_statement())
    add(wrapper, [parser.NODE_RETURN, [parser.EXPR_VAR, result_name]])

    VTime inner = rawlower.with_source([parser.NODE_FUNC, inner_name, params, get(ordinary, 3)], target)
    VTime outer = rawlower.with_source([parser.NODE_FUNC, original_name, params, wrapper], target)
    return rawlower.ok([inner, outer])
  }

  if kind == parser.NODE_WHILE {
    VTime guarded = rawlower.with_source([kind, get(ordinary, 1), get(ordinary, 2), rawlower.inject_return_exit(get(ordinary, 3)), rawlower.inject_return_exit(get(ordinary, 4)), rawlower.inject_return_exit(get(ordinary, 5))], target)
    return rawlower.ok([rawlower.enter_statement(attributes), guarded, rawlower.exit_statement()])
  }

  return rawlower.fail("memory attributes require a function or while", target)
}

func anys VTime rawlower.decorator_body(anys VTime name) {
  pick(rawlower.decorator_defs): definition {
    if get(definition, 0) == name {
      return get(definition, 1)
    }
  }
  return NONE
}

func anys VTime rawlower.decorator_scope_policy(anys VTime name) {
  VTime body = rawlower.decorator_body(name)
  if body == NONE {
    return NONE
  }
  if len(body) != 3 {
    return NONE
  }

  VTime enter_statement = get(body, 0)
  VTime run_statement = get(body, 1)
  VTime exit_statement = get(body, 2)
  if ((parser.node_kind(enter_statement) != parser.NODE_EXPR) or (parser.node_kind(run_statement) != parser.NODE_EXPR)) or (parser.node_kind(exit_statement) != parser.NODE_EXPR) {
    return NONE
  }
  VTime enter = get(enter_statement, 1)
  VTime run = get(run_statement, 1)
  VTime exit_call = get(exit_statement, 1)
  if ((parser.expr_kind(enter) != parser.EXPR_CALL) or (parser.expr_kind(run) != parser.EXPR_CALL)) or (parser.expr_kind(exit_call) != parser.EXPR_CALL) {
    return NONE
  }
  if ((get(enter, 1) != "memory._scope_enter") or (get(run, 1) != "run")) or (get(exit_call, 1) != "memory._scope_exit") {
    return NONE
  }
  if ((len(get(enter, 2)) != 1) or (len(get(run, 2)) != 1)) or (len(get(exit_call, 2)) != 0) {
    return NONE
  }
  VTime run_target = get(get(run, 2), 0)
  if parser.expr_kind(run_target) != parser.EXPR_VAR {
    return NONE
  }
  if get(run_target, 1) != "decor" {
    return NONE
  }
  VTime policy_list = get(get(enter, 2), 0)
  if parser.expr_kind(policy_list) != parser.EXPR_LIST {
    return NONE
  }
  VTime policies = get(policy_list, 1)
  if len(policies) != 1 {
    return NONE
  }
  VTime policy_expr = get(policies, 0)
  if parser.expr_kind(policy_expr) != parser.EXPR_STR {
    return NONE
  }
  VTime policy = get(policy_expr, 1)
  if ((policy == "marked") or (policy == "collector")) or (policy == "flee") {
    return policy
  }
  return NONE
}

func anys VTime rawlower.decorator_expr(anys VTime expression, anys VTime inner_name, anys VTime call_args, anys VTime target_name) {
  if expression == NONE {
    return NONE
  }
  VTime kind = parser.expr_kind(expression)
  if kind == parser.EXPR_VAR {
    if get(expression, 1) == "decor" {
      return [parser.EXPR_STR, target_name]
    }
    return expression
  }
  if kind == parser.EXPR_CALL {
    VTime name = get(expression, 1)
    VTime args = get(expression, 2)
    if name == "run" {
      if len(args) == 1 {
        if parser.expr_kind(get(args, 0)) == parser.EXPR_VAR {
          if get(get(args, 0), 1) == "decor" {
            if inner_name != NONE {
              return rawlower.call_expr(inner_name, call_args)
            }
          }
        }
      }
    }
    if name == "runstep" {
      if len(args) == 1 {
        if parser.expr_kind(get(args, 0)) == parser.EXPR_VAR {
          if get(get(args, 0), 1) == "decor" {
            if rawlower.decorator_step_state != NONE {
              return rawlower.call_expr("std::__decorator_step", [[parser.EXPR_VAR, rawlower.decorator_step_state]])
            }
          }
        }
      }
    }
    VTime rewritten = []
    pick(args): arg {
      add(rewritten, rawlower.decorator_expr(arg, inner_name, call_args, target_name))
    }
    return [parser.EXPR_CALL, name, rewritten]
  }
  if kind == parser.EXPR_UNARY {
    return [kind, get(expression, 1), rawlower.decorator_expr(get(expression, 2), inner_name, call_args, target_name)]
  }
  if kind == parser.EXPR_BINARY {
    return [kind, get(expression, 1), rawlower.decorator_expr(get(expression, 2), inner_name, call_args, target_name), rawlower.decorator_expr(get(expression, 3), inner_name, call_args, target_name)]
  }
  if kind == parser.EXPR_LIST {
    VTime items = []
    pick(get(expression, 1)): item {
      add(items, rawlower.decorator_expr(item, inner_name, call_args, target_name))
    }
    return [kind, items]
  }
  if kind == parser.EXPR_INDEX {
    return [kind, rawlower.decorator_expr(get(expression, 1), inner_name, call_args, target_name), rawlower.decorator_expr(get(expression, 2), inner_name, call_args, target_name)]
  }
  return expression
}

func anys VTime rawlower.decorator_expr_has_step(anys VTime expression) {
  if expression == NONE {
    return false
  }
  VTime kind = parser.expr_kind(expression)
  if kind == parser.EXPR_CALL {
    if get(expression, 1) == "runstep" {
      return true
    }
    pick(get(expression, 2)): arg {
      if rawlower.decorator_expr_has_step(arg) {
        return true
      }
    }
    return false
  }
  if kind == parser.EXPR_UNARY {
    return rawlower.decorator_expr_has_step(get(expression, 2))
  }
  if kind == parser.EXPR_BINARY {
    return (rawlower.decorator_expr_has_step(get(expression, 2))) or (rawlower.decorator_expr_has_step(get(expression, 3)))
  }
  if kind == parser.EXPR_LIST {
    pick(get(expression, 1)): item {
      if rawlower.decorator_expr_has_step(item) {
        return true
      }
    }
    return false
  }
  if kind == parser.EXPR_INDEX {
    return (rawlower.decorator_expr_has_step(get(expression, 1))) or (rawlower.decorator_expr_has_step(get(expression, 2)))
  }
  if kind == parser.EXPR_SLICE {
    if rawlower.decorator_expr_has_step(get(expression, 1)) {
      return true
    }
    if rawlower.decorator_expr_has_step(get(expression, 2)) {
      return true
    }
    if rawlower.decorator_expr_has_step(get(expression, 3)) {
      return true
    }
    return rawlower.decorator_expr_has_step(get(expression, 4))
  }
  return false
}

func anys VTime rawlower.decorator_body_has_step(anys VTime statements) {
  pick(statements): statement {
    VTime kind = parser.node_kind(statement)
    if kind == parser.NODE_EXPR {
      if rawlower.decorator_expr_has_step(get(statement, 1)) {
        return true
      }
    }
    if kind == parser.NODE_OUT or kind == parser.NODE_RETURN {
      if rawlower.decorator_expr_has_step(get(statement, 1)) {
        return true
      }
    }
    if kind == parser.NODE_VTIME_DECL {
      if rawlower.decorator_expr_has_step(get(statement, 2)) {
        return true
      }
    }
    if kind == parser.NODE_DECL {
      if rawlower.decorator_expr_has_step(get(statement, 3)) {
        return true
      }
    }
    if kind == parser.NODE_ASSIGN {
      if rawlower.decorator_expr_has_step(get(statement, 3)) {
        return true
      }
    }
    if kind == parser.NODE_IF {
      if rawlower.decorator_expr_has_step(get(statement, 1)) {
        return true
      }
      if rawlower.decorator_body_has_step(get(statement, 2)) {
        return true
      }
      if rawlower.decorator_body_has_step(get(statement, 3)) {
        return true
      }
    }
    if kind == parser.NODE_WHILE {
      if rawlower.decorator_expr_has_step(get(statement, 1)) {
        return true
      }
      if rawlower.decorator_body_has_step(get(statement, 3)) {
        return true
      }
    }
    if kind == parser.NODE_MATCH {
      if rawlower.decorator_expr_has_step(get(statement, 1)) {
        return true
      }
      pick(get(statement, 2)): case_entry {
        if rawlower.decorator_body_has_step(get(case_entry, 1)) {
          return true
        }
      }
      if rawlower.decorator_body_has_step(get(statement, 3)) {
        return true
      }
    }
    if kind == parser.NODE_PICK {
      if rawlower.decorator_expr_has_step(get(statement, 1)) {
        return true
      }
      if rawlower.decorator_body_has_step(get(statement, 3)) {
        return true
      }
    }
  }
  return false
}

func anys VTime rawlower.decorator_runs_target(anys VTime expression) {
  if parser.expr_kind(expression) != parser.EXPR_CALL {
    return false
  }
  if get(expression, 1) != "run" {
    return false
  }
  VTime args = get(expression, 2)
  if len(args) != 1 {
    return false
  }
  VTime target = get(args, 0)
  return (parser.expr_kind(target) == parser.EXPR_VAR) and (get(target, 1) == "decor")
}

func anys VTime rawlower.decorator_block(anys VTime statements, anys VTime inner_name, anys VTime call_args, anys VTime target_name, anys VTime result_name) {
  VTime result = []
  pick(statements): statement {
    VTime kind = parser.node_kind(statement)
    if kind == parser.NODE_EXPR {
      VTime expression = get(statement, 1)
      if parser.expr_kind(expression) == parser.EXPR_CALL {
        if get(expression, 1) == "stoprun" {
          VTime args = get(expression, 2)
          VTime payload = [parser.EXPR_NONE]
          if len(args) == 1 {
            payload = rawlower.decorator_expr(get(args, 0), inner_name, call_args, target_name)
          }
          if len(args) <= 1 {
            add(result, rawlower.with_source([parser.NODE_RETURN, payload], statement))
          } else {
            add(result, rawlower.with_source([parser.NODE_ERROR, "stoprun accepts zero or one argument"], statement))
          }
          continue
        }
        if get(expression, 1) == "run" {
          add(result, rawlower.with_source([parser.NODE_ASSIGN, result_name, "=", rawlower.decorator_expr(expression, inner_name, call_args, target_name)], statement))
          continue
        }
      }
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(expression, inner_name, call_args, target_name)], statement))
      continue
    }
    if kind == parser.NODE_OUT {
      VTime output_value = get(statement, 1)
      if rawlower.decorator_runs_target(output_value) {
        add(result, rawlower.with_source([parser.NODE_ASSIGN, result_name, "=", rawlower.decorator_expr(output_value, inner_name, call_args, target_name)], statement))
        add(result, rawlower.with_source([kind, [parser.EXPR_VAR, result_name]], statement))
        continue
      }
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(output_value, inner_name, call_args, target_name)], statement))
      continue
    }
    if kind == parser.NODE_RETURN {
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), inner_name, call_args, target_name)], statement))
      continue
    }
    if kind == parser.NODE_VTIME_DECL {
      VTime initializer = get(statement, 2)
      add(result, rawlower.with_source([kind, get(statement, 1), rawlower.decorator_expr(initializer, inner_name, call_args, target_name)], statement))
      if rawlower.decorator_runs_target(initializer) {
        add(result, [parser.NODE_ASSIGN, result_name, "=", [parser.EXPR_VAR, get(statement, 1)]])
      }
      continue
    }
    if kind == parser.NODE_DECL {
      VTime initializer = get(statement, 3)
      add(result, rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.decorator_expr(initializer, inner_name, call_args, target_name)], statement))
      if rawlower.decorator_runs_target(initializer) {
        add(result, [parser.NODE_ASSIGN, result_name, "=", [parser.EXPR_VAR, get(statement, 2)]])
      }
      continue
    }
    if kind == parser.NODE_LIST_DECL {
      VTime initializer = get(statement, 2)
      add(result, rawlower.with_source([kind, get(statement, 1), rawlower.decorator_expr(initializer, inner_name, call_args, target_name)], statement))
      if rawlower.decorator_runs_target(initializer) {
        add(result, [parser.NODE_ASSIGN, result_name, "=", [parser.EXPR_VAR, get(statement, 1)]])
      }
      continue
    }
    if kind == parser.NODE_ASSIGN {
      VTime assigned_value = get(statement, 3)
      add(result, rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.decorator_expr(assigned_value, inner_name, call_args, target_name)], statement))
      if rawlower.decorator_runs_target(assigned_value) {
        add(result, [parser.NODE_ASSIGN, result_name, "=", [parser.EXPR_VAR, get(statement, 1)]])
      }
      continue
    }
    if kind == parser.NODE_IF {
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), inner_name, call_args, target_name), rawlower.decorator_block(get(statement, 2), inner_name, call_args, target_name, result_name), rawlower.decorator_block(get(statement, 3), inner_name, call_args, target_name, result_name)], statement))
      continue
    }
    if kind == parser.NODE_WHILE {
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), inner_name, call_args, target_name), rawlower.decorator_expr(get(statement, 2), inner_name, call_args, target_name), rawlower.decorator_block(get(statement, 3), inner_name, call_args, target_name, result_name), rawlower.decorator_block(get(statement, 4), inner_name, call_args, target_name, result_name), rawlower.decorator_block(get(statement, 5), inner_name, call_args, target_name, result_name)], statement))
      continue
    }
    if kind == parser.NODE_MATCH {
      VTime cases = []
      pick(get(statement, 2)): case_entry {
        add(cases, [get(case_entry, 0), rawlower.decorator_block(get(case_entry, 1), inner_name, call_args, target_name, result_name)])
      }
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), inner_name, call_args, target_name), cases, rawlower.decorator_block(get(statement, 3), inner_name, call_args, target_name, result_name)], statement))
      continue
    }
    if kind == parser.NODE_PICK {
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), inner_name, call_args, target_name), get(statement, 2), rawlower.decorator_block(get(statement, 3), inner_name, call_args, target_name, result_name)], statement))
      continue
    }
    add(result, statement)
  }
  return result
}

func anys VTime rawlower.wrap_function_decorator(anys VTime function, anys VTime decorator_name) {
  VTime body = rawlower.decorator_body(decorator_name)
  if body == NONE {
    return rawlower.fail(join(["unknown decorator `", decorator_name, "`"], ""), function)
  }
  VTime name = get(function, 1)
  VTime inner_name = rawlower.unique("apldecor_inner_n")
  VTime result_name = rawlower.unique("apldecor.result.n")
  VTime params = get(function, 2)
  VTime args = []
  pick(params): param {
    add(args, [parser.EXPR_VAR, param])
  }
  VTime wrapper = [[parser.NODE_VTIME_DECL, result_name, [parser.EXPR_NONE]]]
  if rawlower.decorator_body_has_step(body) {
    VTime state_name = rawlower.unique("apldecor.step.n")
    rawlower.decorator_step_state = state_name
    VTime begin = rawlower.call_expr("std::__decorator_begin", [[parser.EXPR_STR, inner_name], [parser.EXPR_LIST, args], [parser.EXPR_STR, name]])
    add(wrapper, [parser.NODE_VTIME_DECL, state_name, begin])
    VTime lowered_body = rawlower.decorator_block(body, inner_name, args, name, result_name)
    rawlower.decorator_step_state = NONE
    VTime return_contract = get(function, 4)
    VTime result_call = rawlower.call_expr("std::__decorator_result", [
      [parser.EXPR_VAR, state_name],
      [parser.EXPR_STR, get(return_contract, 0)],
      [parser.EXPR_LIST, args]
    ])
    VTime finalize = [[parser.NODE_IF,
      [parser.EXPR_CALL, "std::__decorator_done", [[parser.EXPR_VAR, state_name]]],
      [[parser.NODE_ASSIGN, result_name, "=", result_call]],
      []]]
    add(finalize, rawlower.call_statement("std::__decorator_end", [[parser.EXPR_VAR, state_name]]))
    wrapper = rawlower.append_all(wrapper, rawlower.decorator_return_block(lowered_body, finalize))
    wrapper = rawlower.append_all(wrapper, finalize)
  } else {
    wrapper = rawlower.append_all(wrapper, rawlower.decorator_block(body, inner_name, args, name, result_name))
  }
  add(wrapper, [parser.NODE_RETURN, [parser.EXPR_VAR, result_name]])
  VTime inner = [parser.NODE_FUNC, inner_name, params, get(function, 3), get(function, 4), get(function, 5)]
  VTime outer = [parser.NODE_FUNC, name, params, wrapper, get(function, 4), get(function, 5)]
  return rawlower.ok([inner, outer])
}

func anys VTime rawlower.decorator_return_block(anys VTime statements, anys VTime continuation) {
  VTime result = []
  pick(statements): statement {
    result = rawlower.append_all(result, rawlower.decorator_return_exit(statement, continuation))
  }
  return result
}

func anys VTime rawlower.decorator_return_exit(anys VTime statement, anys VTime continuation) {
  VTime kind = parser.node_kind(statement)
  if kind == parser.NODE_RETURN {
    VTime saved = rawlower.unique("apldecor.return.n")
    VTime result = [rawlower.with_source([parser.NODE_VTIME_DECL, saved, get(statement, 1)], statement)]
    result = rawlower.append_all(result, continuation)
    add(result, rawlower.with_source([parser.NODE_RETURN, [parser.EXPR_VAR, saved]], statement))
    return result
  }
  if kind == parser.NODE_IF {
    return [rawlower.with_source([kind, get(statement, 1), rawlower.decorator_return_block(get(statement, 2), continuation), rawlower.decorator_return_block(get(statement, 3), continuation)], statement)]
  }
  if kind == parser.NODE_WHILE {
    return [rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.decorator_return_block(get(statement, 3), continuation), rawlower.decorator_return_block(get(statement, 4), continuation), rawlower.decorator_return_block(get(statement, 5), continuation)], statement)]
  }
  if kind == parser.NODE_MATCH {
    VTime cases = []
    pick(get(statement, 2)): case_entry {
      add(cases, [get(case_entry, 0), rawlower.decorator_return_block(get(case_entry, 1), continuation)])
    }
    return [rawlower.with_source([kind, get(statement, 1), cases, rawlower.decorator_return_block(get(statement, 3), continuation)], statement)]
  }
  if kind == parser.NODE_PICK {
    return [rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.decorator_return_block(get(statement, 3), continuation)], statement)]
  }
  return [statement]
}

func anys VTime rawlower.decorator_has_return(anys VTime statement) {
  VTime kind = parser.node_kind(statement)
  if kind == parser.NODE_RETURN {
    return true
  }
  if kind == parser.NODE_IF {
    return (rawlower.block_has_return(get(statement, 2))) or (rawlower.block_has_return(get(statement, 3)))
  }
  if kind == parser.NODE_WHILE {
    if rawlower.block_has_return(get(statement, 3)) {
      return true
    }
    if rawlower.block_has_return(get(statement, 4)) {
      return true
    }
    return rawlower.block_has_return(get(statement, 5))
  }
  if kind == parser.NODE_MATCH {
    pick(get(statement, 2)): case_entry {
      if rawlower.block_has_return(get(case_entry, 1)) {
        return true
      }
    }
    return rawlower.block_has_return(get(statement, 3))
  }
  if kind == parser.NODE_PICK {
    return rawlower.block_has_return(get(statement, 3))
  }
  return false
}

func anys VTime rawlower.block_has_return(anys VTime statements) {
  pick(statements): statement {
    if rawlower.decorator_has_return(statement) {
      return true
    }
  }
  return false
}

func anys VTime rawlower.loop_decorator_block(anys VTime statements, anys VTime target, anys VTime target_name, anys VTime exit_continuation) {
  VTime result = []
  VTime index = 0
  while (index < len(statements)) (-1) {
    VTime statement = get(statements, index)
    VTime kind = parser.node_kind(statement)
    VTime tail = rawlower.loop_decorator_block(statements[index + 1:], target, target_name, exit_continuation)
    if kind == parser.NODE_EXPR {
      VTime expression = get(statement, 1)
      if parser.expr_kind(expression) == parser.EXPR_CALL {
        if get(expression, 1) == "stoprun" {
          VTime args = get(expression, 2)
          if len(args) > 1 {
            add(result, rawlower.with_source([parser.NODE_ERROR, "stoprun accepts zero or one argument"], statement))
            index += 1
            continue
          }
          if len(args) == 1 {
            add(result, rawlower.with_source([parser.NODE_ERROR, "stoprun(value) cannot return a value from a while decorator"], statement))
            index += 1
            continue
          }
          add(result, rawlower.with_source([parser.NODE_BREAK], statement))
          index += 1
          continue
        }
        if get(expression, 1) == "run" {
          VTime args = get(expression, 2)
          if len(args) == 1 {
            if parser.expr_kind(get(args, 0)) == parser.EXPR_VAR {
              if get(get(args, 0), 1) == "decor" {
                VTime continuation = rawlower.append_all(tail[:], exit_continuation)
                if rawlower.block_has_return(target) {
                  result = rawlower.append_all(result, rawlower.decorator_return_block(target, continuation))
                } else {
                  result = rawlower.append_all(result, target)
                }
                result = rawlower.append_all(result, tail)
                return result
              }
            }
          }
        }
      }
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(expression, NONE, [], target_name)], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_OUT {
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), NONE, [], target_name)], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_VTIME_DECL {
      add(result, rawlower.with_source([kind, get(statement, 1), rawlower.decorator_expr(get(statement, 2), NONE, [], target_name)], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_DECL {
      add(result, rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.decorator_expr(get(statement, 3), NONE, [], target_name)], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_ASSIGN {
      add(result, rawlower.with_source([kind, get(statement, 1), get(statement, 2), rawlower.decorator_expr(get(statement, 3), NONE, [], target_name)], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_IF {
      VTime branch_continuation = rawlower.append_all(tail[:], exit_continuation)
      VTime then_body = rawlower.loop_decorator_block(get(statement, 2), target, target_name, branch_continuation)
      VTime else_body = rawlower.loop_decorator_block(get(statement, 3), target, target_name, branch_continuation)
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), NONE, [], target_name), then_body, else_body], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_WHILE {
      VTime nested_continuation = rawlower.append_all(tail[:], exit_continuation)
      VTime loop_body = rawlower.loop_decorator_block(get(statement, 3), target, target_name, nested_continuation)
      VTime limit_body = rawlower.loop_decorator_block(get(statement, 4), target, target_name, nested_continuation)
      VTime else_body = rawlower.loop_decorator_block(get(statement, 5), target, target_name, nested_continuation)
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), NONE, [], target_name), rawlower.decorator_expr(get(statement, 2), NONE, [], target_name), loop_body, limit_body, else_body], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_MATCH {
      VTime cases = []
      pick(get(statement, 2)): case_entry {
        add(cases, [get(case_entry, 0), rawlower.loop_decorator_block(get(case_entry, 1), target, target_name, rawlower.append_all(tail[:], exit_continuation))])
      }
      VTime default_body = rawlower.loop_decorator_block(get(statement, 3), target, target_name, rawlower.append_all(tail[:], exit_continuation))
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), NONE, [], target_name), cases, default_body], statement))
      index += 1
      continue
    }
    if kind == parser.NODE_PICK {
      VTime pick_body = rawlower.loop_decorator_block(get(statement, 3), target, target_name, rawlower.append_all(tail[:], exit_continuation))
      add(result, rawlower.with_source([kind, rawlower.decorator_expr(get(statement, 1), NONE, [], target_name), get(statement, 2), pick_body], statement))
      index += 1
      continue
    }
    add(result, statement)
    index += 1
  }
  return result
}

func anys VTime rawlower.wrap_loop_decorator(anys VTime target, anys VTime decorator_name) {
  VTime body = rawlower.decorator_body(decorator_name)
  if body == NONE {
    return rawlower.fail(join(["unknown decorator `", decorator_name, "`"], ""), get(target, 0))
  }
  if rawlower.decorator_body_has_step(body) {
    return rawlower.fail("runstep(decor) is currently supported only for function decorators", get(target, 0))
  }
  VTime wrapper = rawlower.loop_decorator_block(body, target, "while", [])
  VTime scope = [parser.NODE_WHILE, [parser.EXPR_BOOL, true], [parser.EXPR_INT, 1], wrapper, [], []]
  return rawlower.ok([scope])
}

func anys VTime rawlower.lower_attributed(anys VTime attributes, anys VTime target, anys VTime includes) {
  VTime memory_attributes = []
  VTime custom_attributes = []
  pick(attributes): attribute {
    if rawlower.decorator_body(attribute) == NONE {
      if ((attribute == "marked") or (attribute == "collector")) or (attribute == "flee") {
        return rawlower.fail("memory attributes require include >> raw_memory", target)
      }
      return rawlower.fail(join(["unknown decorator `", attribute, "`"], ""), target)
    }
    VTime scope_policy = rawlower.decorator_scope_policy(attribute)
    if scope_policy == NONE {
      add(custom_attributes, attribute)
    } else {
      add(memory_attributes, scope_policy)
    }
  }
  VTime lowered = NONE
  if len(memory_attributes) > 0 {
    lowered = rawlower.lower_memory_attributed(memory_attributes, target, includes)
  } else {
    lowered = rawlower.lower_ordinary(target, includes)
  }
  if get(lowered, 0) != true {
    return lowered
  }
  VTime functions = get(lowered, 1)
  VTime index = len(custom_attributes) - 1
  while (index >= 0) (-1) {
    if parser.node_kind(target) == parser.NODE_WHILE {
      VTime wrapped_loop = rawlower.wrap_loop_decorator(functions, get(custom_attributes, index))
      if get(wrapped_loop, 0) != true {
        return wrapped_loop
      }
      functions = get(wrapped_loop, 1)
      index -= 1
      continue
    }
    VTime current = get(functions, len(functions) - 1)
    if parser.node_kind(current) != parser.NODE_FUNC {
      return rawlower.fail("decorator target must be a function or while", target)
    }
    VTime wrapped = rawlower.wrap_function_decorator(current, get(custom_attributes, index))
    if get(wrapped, 0) != true {
      return wrapped
    }
    pop(functions)
    functions = rawlower.append_all(functions, get(wrapped, 1))
    index -= 1
  }
  return rawlower.ok(functions)
}

func anys VTime rawlower.lower_block(anys VTime statements, anys VTime includes) {
  VTime result = []

  pick(statements): statement {
    if parser.node_kind(statement) == parser.NODE_DECORATOR {
      return rawlower.fail("decorator declarations must be at top level", statement)
    }
    VTime lowered = NONE
    if parser.node_kind(statement) == parser.NODE_ATTRIBUTED {
      lowered = rawlower.lower_attributed(get(statement, 1), get(statement, 2), includes)
    } else {
      lowered = rawlower.lower_ordinary(statement, includes)
    }
    if get(lowered, 0) != true {
      return lowered
    }
    result = rawlower.append_all(result, get(lowered, 1))
  }

  return rawlower.ok(result)
}

func anys VTime rawlower.lower(anys VTime statements, anys VTime includes, anys VTime exclusions, anys VTime libraries) {
  rawlower.next_id = 0
  VTime source_statements = []
  while (len(rawlower.decorator_defs) > 0) (-1) {
    pop(rawlower.decorator_defs)
  }
  pick(libraries): library {
    if rawlower.includes(includes, get(library, 0)) {
      if len(library) > 2 {
        pick(get(library, 2)): declaration {
          VTime imported_name = get(declaration, 1)
          if rawlower.decorator_is_excluded(exclusions, get(library, 0), imported_name) {
            continue
          }
          VTime imported_validation = rawlower.validate_block(get(declaration, 2), false)
          if get(imported_validation, 0) != true {
            return imported_validation
          }
          if rawlower.decorator_body(imported_name) != NONE {
            return rawlower.fail(join(["duplicate imported decorator `", imported_name, "`"], ""), declaration)
          }
          add(rawlower.decorator_defs, [imported_name, get(declaration, 2)])
        }
      }
    }
  }
  pick(statements): statement {
    if parser.node_kind(statement) == parser.NODE_DECORATOR {
      VTime decorator_validation = rawlower.validate_block(get(statement, 2), false)
      if get(decorator_validation, 0) != true {
        return decorator_validation
      }
      if rawlower.decorator_body(get(statement, 1)) != NONE {
        return rawlower.fail(join(["duplicate decorator `", get(statement, 1), "`"], ""), statement)
      }
      add(rawlower.decorator_defs, [get(statement, 1), get(statement, 2)])
    } else {
      add(source_statements, statement)
    }
  }
  VTime validation = rawlower.validate_block(statements, false)
  if get(validation, 0) != true {
    return validation
  }
  if rawlower.block_has_attribute(source_statements) != true {
    return rawlower.ok(source_statements)
  }
  return rawlower.lower_block(source_statements, includes)
}
