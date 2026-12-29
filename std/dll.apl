# Typed shared-library import lowering.
#
# `include >> "name.dll"` or `include >> "libname.so"` declares a
# dynamic-library capability.  A matching
# `DLLfunc` declaration is lowered to the tracked host foreign boundary; it
# never creates an unrestricted indirect call from APL source.

AVInt dlllower.next_id = 0

func anys VTime dlllower.ok(anys VTime value) {
  return [true, value]
}

func anys VTime dlllower.fail(anys VTime message, anys VTime node) {
  return [false, message, node]
}

func anys VTime dlllower.includes(anys VTime values, anys VTime requested) {
  pick(values): value {
    if value == requested {
      return true
    }
  }
  return false
}

func anys VTime dlllower.unique(anys VTime prefix) {
  VTime id = dlllower.next_id
  dlllower.next_id += 1
  return join([prefix, str(id)], "")
}

func anys VTime dlllower.library_namespace(anys VTime library) {
  VTime parts = split(library, ".")
  if len(parts) < 2 {
    return NONE
  }
  if (get(parts, 1) != "dll") and (get(parts, 1) != "so") {
    return NONE
  }
  if len(get(parts, 0)) == 0 {
    return NONE
  }
  return get(parts, 0)
}

func anys VTime dlllower.library_name_is_valid(anys VTime library) {
  if (contains(library, "/")) or (contains(library, "\\")) {
    return false
  }
  return dlllower.library_namespace(library) != NONE
}

func anys VTime dlllower.find_library(anys VTime libraries, anys VTime namespace_name) {
  pick(libraries): library {
    if dlllower.library_namespace(library) == namespace_name {
      return library
    }
  }
  return NONE
}

func anys VTime dlllower.abi_type(anys VTime contract) {
  if get(contract, 1) == "ABI" {
    return get(contract, 0)
  }
  if get(contract, 1) != "AV" {
    return NONE
  }
  VTime value_type = get(contract, 0)
  if value_type == "Int" {
    return "Int"
  }
  if value_type == "Bool" {
    return "Bool"
  }
  return NONE
}

# The raw ABI is an implementation detail of a DLL boundary.  Once lowered,
# calls return normal public APL values: integers become AVInt, BOOL becomes
# AVBool, a non-null pointer becomes an opaque capability, and a void call is
# a statement-level AVInt zero.
func anys VTime dlllower.apl_contract(anys VTime contract) {
  if get(contract, 1) != "ABI" {
    return contract
  }
  if get(contract, 0) == "Bool" {
    return ["Bool", "AV"]
  }
  if get(contract, 0) == "Ptr" {
    return ["VTime", "anys"]
  }
  return ["Int", "AV"]
}

func anys VTime dlllower.apl_parameter_contract(anys VTime contract) {
  # Pointer parameters accept registered raw-memory descriptors, which are
  # structured values rather than AVInt.
  if (get(contract, 1) == "ABI") and (get(contract, 0) == "Ptr") {
    return ["VTime", "anys"]
  }
  return dlllower.apl_contract(contract)
}

func anys VTime dlllower.apl_contracts(anys VTime contracts) {
  VTime result = []
  pick(contracts): contract {
    add(result, dlllower.apl_parameter_contract(contract))
  }
  return result
}

func anys VTime dlllower.call_expr(anys VTime name, anys VTime args) {
  return [parser.EXPR_CALL, name, args]
}

func anys VTime dlllower.var_expr(anys VTime name) {
  return [parser.EXPR_VAR, name]
}

func anys VTime dlllower.bool_word_function() {
  return [parser.NODE_FUNC, "apldll.bool_word", ["value"], [
    [parser.NODE_IF, [parser.EXPR_VAR, "value"], [[parser.NODE_RETURN, [parser.EXPR_INT, 1]]], []],
    [parser.NODE_RETURN, [parser.EXPR_INT, 0]]
  ], ["Int", "AV"], [["Bool", "AV"]]]
}

func AVBool dlllower.has_bool_parameter(anys VTime statements) {
  pick(statements): statement {
    if parser.node_kind(statement) == parser.NODE_DLL_FUNC {
      pick(get(statement, 4)): contract {
        if get(contract, 0) == "Bool" {
          return true
        }
      }
    }
  }
  return false
}

func anys VTime dlllower.call_args(anys VTime params, anys VTime contracts) {
  VTime args = []
  VTime index = 0
  while (index < len(params)) (-1) {
    VTime value = dlllower.var_expr(get(params, index))
    if get(get(contracts, index), 0) == "Bool" {
      # APL's `int` does not implicitly convert bool text. The generated
      # helper keeps Boolean ABI parameters precise: false -> 0, true -> 1.
      value = dlllower.call_expr("apldll.bool_word", [value])
    }
    add(args, value)
    index += 1
  }
  return args
}

func anys VTime dlllower.abi_args(anys VTime contracts) {
  VTime types = []
  pick(contracts): contract {
    add(types, [parser.EXPR_STR, dlllower.abi_type(contract)])
  }
  return [parser.EXPR_LIST, types]
}

func anys VTime dlllower.lower_function(anys VTime node, anys VTime libraries) {
  VTime full_name = get(node, 1)
  VTime parts = split(full_name, "::")
  if len(parts) != 2 {
    return dlllower.fail("DLLfunc name must use exactly one namespace: dll::Function", node)
  }
  VTime namespace_name = get(parts, 0)
  VTime symbol_name = get(parts, 1)
  VTime library = dlllower.find_library(libraries, namespace_name)
  if library == NONE {
    return dlllower.fail(join(["DLLfunc namespace `", namespace_name, "` has no matching shared-library include"], ""), node)
  }

  VTime return_contract = get(node, 3)
  VTime result_abi = dlllower.abi_type(return_contract)
  if result_abi == NONE {
    return dlllower.fail("DLLfunc currently supports ABI integer, Bool, Ptr, and Void contracts", node)
  }
  VTime contracts = get(node, 4)
  pick(contracts): contract {
    if dlllower.abi_type(contract) == NONE {
      return dlllower.fail("DLLfunc currently supports supported ABI parameter contracts", node)
    }
  }

  VTime params = get(node, 2)
  VTime library_var = dlllower.unique("apldll_library_")
  VTime procedure_var = dlllower.unique("apldll_procedure_")
  VTime result_var = dlllower.unique("apldll_result_")
  VTime body = []
  add(body, [parser.NODE_VTIME_DECL, library_var, dlllower.call_expr("std::windows_load_library", [[parser.EXPR_STR, library]])])
  add(body, [parser.NODE_VTIME_DECL, procedure_var, dlllower.call_expr("std::windows_get_procedure", [dlllower.var_expr(library_var), [parser.EXPR_STR, symbol_name], dlllower.abi_args(contracts), [parser.EXPR_STR, result_abi]])])
  add(body, [parser.NODE_VTIME_DECL, result_var, dlllower.call_expr("std::windows_call", [dlllower.var_expr(procedure_var), [parser.EXPR_LIST, dlllower.call_args(params, contracts)]])])
  add(body, [parser.NODE_EXPR, dlllower.call_expr("std::windows_close_library", [dlllower.var_expr(library_var)])])
  VTime result = dlllower.var_expr(result_var)
  if get(return_contract, 0) == "Bool" {
    # Win32 BOOL is an integer ABI value, not APL's textual bool conversion.
    # `bool(1)` is intentionally not a general APL conversion, so normalize
    # it at the boundary before the value enters normal APL code.
    result = [parser.EXPR_BINARY, "!=", result, [parser.EXPR_INT, 0]]
  }
  if get(return_contract, 0) == "Void" {
    result = [parser.EXPR_INT, 0]
  }
  add(body, [parser.NODE_RETURN, result])
  return dlllower.ok([parser.NODE_FUNC, join(split(full_name, "::"), "."), params, body, dlllower.apl_contract(return_contract), dlllower.apl_contracts(contracts)])
}

func anys VTime dlllower.lower(anys VTime statements) {
  dlllower.next_id = 0
  VTime libraries = []
  pick(statements): statement {
    if parser.node_kind(statement) == parser.NODE_DLL_INCLUDE {
      VTime library = get(statement, 1)
      if dlllower.library_name_is_valid(library) != true {
        return dlllower.fail("dynamic-library include must be a simple filename such as \"libc.so.6\" or \"kernel32.dll\"", statement)
      }
      if dlllower.includes(libraries, library) {
        return dlllower.fail(join(["duplicate DLL include `", library, "`"], ""), statement)
      }
      add(libraries, library)
    }
  }

  VTime result = []
  if dlllower.has_bool_parameter(statements) {
    add(result, dlllower.bool_word_function())
  }
  pick(statements): statement {
    VTime kind = parser.node_kind(statement)
    if kind == parser.NODE_DLL_INCLUDE {
      continue
    }
    if kind == parser.NODE_DLL_FUNC {
      VTime lowered = dlllower.lower_function(statement, libraries)
      if get(lowered, 0) != true {
        return lowered
      }
      add(result, get(lowered, 1))
      continue
    }
    add(result, statement)
  }
  return dlllower.ok(result)
}
