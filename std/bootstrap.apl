# APL bootstrap facade.
# This module exposes the APL-owned source -> tokens -> AST -> IR -> VM pipeline
# as one stable namespace for compiled APL programs.

func anys VTime bootstrap.has_symbol(anys VTime symbols, anys VTime name) {
  pick(symbols): symbol {
    if get(symbol, 0) == name {
      return true
    }
  }
  return false
}

func anys VTime bootstrap.with_host_symbols(anys VTime symbols) {
  VTime result = symbols[:]
  pick(host.EXTERNAL_SYMBOLS): symbol {
    if bootstrap.has_symbol(result, get(symbol, 0)) != true {
      add(result, symbol)
    }
  }
  return result
}

func anys VTime bootstrap.tokens(anys VTime source) {
  return lexer.tokenize(source)
}

func anys VTime bootstrap.ast(anys VTime source) {
  return parser.parse_source_with_positions(source)
}

func anys VTime bootstrap.requested_libraries_report(anys VTime source) {
  VTime statements = bootstrap.ast(source)
  VTime libraries = []

  pick(statements): statement {
    VTime kind = parser.node_kind(statement)

    if kind == parser.NODE_ERROR {
      return [vm.FLOW_FAIL, get(statement, 1)]
    }

    if kind == parser.NODE_INCLUDE {
      VTime library = get(statement, 1)

      if checker.composition_name_is_valid(library) != true {
        return [vm.FLOW_FAIL, join(["invalid library name `", library, "`"], "")]
      }

      if library != "base" {
        if checker.value_exists(libraries, library) != true {
          add(libraries, library)
        }
      }
    }
  }

  return [vm.FLOW_OK, libraries]
}

func anys VTime bootstrap.requested_libraries(anys VTime source) {
  return get(bootstrap.requested_libraries_report(source), 1)
}

func anys VTime bootstrap.ir(anys VTime source) {
  return ir.compile_ast(bootstrap.ast(source))
}

func anys VTime bootstrap.ir_has_error(anys VTime program) {
  pick(program): instruction {
    if ir.opcode(instruction) == ir.OP_ERROR {
      return true
    }
  }

  return false
}

func anys VTime bootstrap.ir_error(anys VTime program) {
  pick(program): instruction {
    if ir.opcode(instruction) == ir.OP_ERROR {
      return get(instruction, 1)
    }
  }

  return NONE
}

func anys VTime bootstrap.check_error(anys VTime source, anys VTime checked) {
  VTime message = get(checked, 1)

  if len(message) >= 15 {
    if message[0:15] == "parse error at " {
      return message
    }
  }

  if len(checked) >= 3 {
    return parser.source_diagnostic(source, get(checked, 2), "semantic error", message)
  }

  return message
}

func anys VTime bootstrap.located_check_error(anys VTime source, anys VTime checked) {
  VTime message = get(checked, 1)

  if len(message) >= 15 {
    if message[0:15] == "parse error at " {
      return message
    }
  }

  VTime located = checker.validate_report(parser.parse_source_with_positions(source))

  if get(located, 0) == checker.STATUS_OK {
    return message
  }

  return bootstrap.check_error(source, located)
}

func anys VTime bootstrap.located_check_error_with_symbols(anys VTime source, anys VTime checked, anys VTime symbols) {
  VTime message = get(checked, 1)

  if len(message) >= 15 {
    if message[0:15] == "parse error at " {
      return message
    }
  }

  VTime ast = parser.parse_source_with_positions(source)
  VTime located = checker.validate_report_with_symbols(ast, symbols)

  if get(located, 0) == checker.STATUS_OK {
    return message
  }

  return bootstrap.check_error(source, located)
}

func anys VTime bootstrap.located_check_error_with_libraries(anys VTime source, anys VTime checked, anys VTime symbols, anys VTime libraries) {
  VTime message = get(checked, 1)

  if len(message) >= 15 {
    if message[0:15] == "parse error at " {
      return message
    }
  }

  VTime ast = parser.parse_source_with_positions(source)
  VTime located = checker.validate_report_with_library_symbols(ast, symbols, libraries)

  if get(located, 0) == checker.STATUS_OK {
    return message
  }

  return bootstrap.check_error(source, located)
}

func anys VTime bootstrap.compile_with_symbols_report(anys VTime source) {
  VTime ast = bootstrap.ast(source)
  VTime checked = checker.validate_report_with_symbols(ast, host.EXTERNAL_SYMBOLS)

  if get(checked, 0) != checker.STATUS_OK {
    return [vm.FLOW_FAIL, bootstrap.located_check_error(source, checked)]
  }

  VTime program = ir.compile_ast(get(checked, 1))

  if bootstrap.ir_has_error(program) {
    return [vm.FLOW_FAIL, bootstrap.ir_error(program)]
  }

  return [vm.FLOW_OK, program, get(checked, 2), get(checked, 3), get(checked, 4)]
}

func anys VTime bootstrap.compile_without_host_symbols_report(anys VTime source) {
  VTime ast = bootstrap.ast(source)
  # The base/runtime source contains the definitions of the host boundary
  # itself.  Do not inject its external signatures while checking that source:
  # doing so would make every host function look like a duplicate declaration.
  VTime checked = checker.validate_report(ast)

  if get(checked, 0) != checker.STATUS_OK {
    return [vm.FLOW_FAIL, bootstrap.located_check_error(source, checked)]
  }

  VTime program = ir.compile_ast(get(checked, 1))

  if bootstrap.ir_has_error(program) {
    return [vm.FLOW_FAIL, bootstrap.ir_error(program)]
  }

  return [vm.FLOW_OK, program, get(checked, 2), get(checked, 3), get(checked, 4)]
}

func anys VTime bootstrap.validate_module_with_optional_host_symbols(anys VTime ast, anys VTime symbols, anys VTime source) {
  # A standalone library normally calls host::... without declaring those
  # functions.  Import the explicit contract only for sources that use the
  # boundary.  Runtime sources that define `host.*` themselves therefore do
  # not see duplicate external declarations, and unrelated module errors do
  # not trigger a second full checker pass.
  VTime available = symbols
  if contains(source, "host::") {
    available = bootstrap.with_host_symbols(symbols)
  }
  return checker.validate_report_with_symbols(ast, available)
}

func anys VTime bootstrap.compile_report(anys VTime source) {
  VTime compiled = bootstrap.compile_with_symbols_report(source)

  if get(compiled, 0) != vm.FLOW_OK {
    return compiled
  }

  return [vm.FLOW_OK, get(compiled, 1)]
}

func anys VTime bootstrap.source_decorators(anys VTime ast) {
  VTime decorators = []
  pick(ast): statement {
    if parser.node_kind(statement) == parser.NODE_DECORATOR {
      add(decorators, statement)
    }
  }
  return decorators
}

func anys VTime bootstrap.module_report(anys VTime source) {
  VTime ast = bootstrap.ast(source)
  VTime checked = bootstrap.validate_module_with_optional_host_symbols(ast, [], source)

  if get(checked, 0) != checker.STATUS_OK {
    return [vm.FLOW_FAIL, bootstrap.located_check_error(source, checked)]
  }

  VTime program = ir.compile_ast(get(checked, 1))
  if bootstrap.ir_has_error(program) {
    return [vm.FLOW_FAIL, bootstrap.ir_error(program)]
  }

  VTime compiled = [vm.FLOW_OK, program, get(checked, 2), get(checked, 3), get(checked, 4)]

  if get(compiled, 0) != vm.FLOW_OK {
    return compiled
  }

  # Keep locally declared class/struct surfaces in the module symbol table.
  # Without this, a consumer can see generated getters/setters but cannot
  # lower a typed value such as `Pair first = records::make(...)`.
  VTime symbols = bootstrap.symbols_for_program_report(get(compiled, 1), get(compiled, 2), get(checked, 6))
  if get(symbols, 0) != vm.FLOW_OK {
    return symbols
  }

  return artifact.encode_module_with_decorators_report(get(compiled, 1), get(symbols, 1), bootstrap.source_decorators(ast))
}

func anys VTime bootstrap.module(anys VTime source) {
  return get(bootstrap.module_report(source), 1)
}

func anys VTime bootstrap.modules_report(anys VTime sources) {
  VTime combined = []
  VTime symbols = []
  VTime decorators = []

  pick(sources): source {
    VTime ast = bootstrap.ast(source)
    pick(bootstrap.source_decorators(ast)): declaration {
      add(decorators, declaration)
    }
    VTime checked = bootstrap.validate_module_with_optional_host_symbols(ast, symbols, source)

    if get(checked, 0) != checker.STATUS_OK {
      VTime available = symbols
      if contains(source, "host::") {
        available = bootstrap.with_host_symbols(symbols)
      }
      return [vm.FLOW_FAIL, bootstrap.located_check_error_with_symbols(source, checked, available)]
    }

    VTime extension = ir.compile_ast(get(checked, 1))

    if bootstrap.ir_has_error(extension) {
      return [vm.FLOW_FAIL, bootstrap.ir_error(extension)]
    }

    pick(extension): instruction {
      add(combined, instruction)
    }

    symbols = bootstrap.with_host_symbols(get(checked, 2))
    pick(get(checked, 6)): local_symbol {
      add(symbols, local_symbol)
    }
  }

  VTime exported = bootstrap.symbols_for_program_report(combined, symbols, [])
  if get(exported, 0) != vm.FLOW_OK {
    return exported
  }
  return artifact.encode_module_with_decorators_report(combined, get(exported, 1), decorators)
}

func anys VTime bootstrap.modules(anys VTime sources) {
  return get(bootstrap.modules_report(sources), 1)
}

func anys VTime bootstrap.load_module_report(anys VTime encoded) {
  return artifact.decode_module_report(encoded)
}

func anys VTime bootstrap.load_module(anys VTime encoded) {
  return get(bootstrap.load_module_report(encoded), 1)
}

func anys VTime bootstrap.extend_module_report(anys VTime encoded_module, anys VTime source) {
  VTime module_report = bootstrap.load_module_report(encoded_module)

  if get(module_report, 0) != vm.FLOW_OK {
    return module_report
  }

  VTime module = get(module_report, 1)
  VTime ast = bootstrap.ast(source)
  VTime available_symbols = bootstrap.with_host_symbols(artifact.module_symbols(module))
  VTime checked = checker.validate_report_with_symbols(ast, available_symbols)

  if get(checked, 0) != checker.STATUS_OK {
    return [vm.FLOW_FAIL, bootstrap.located_check_error_with_symbols(source, checked, available_symbols)]
  }

  VTime extension = ir.compile_ast(get(checked, 1))

  if bootstrap.ir_has_error(extension) {
    return [vm.FLOW_FAIL, bootstrap.ir_error(extension)]
  }

  VTime combined = artifact.module_program(module)[:]

  pick(extension): instruction {
    add(combined, instruction)
  }

  VTime exported = bootstrap.symbols_for_program_report(combined, get(checked, 2), get(checked, 6))
  if get(exported, 0) != vm.FLOW_OK {
    return exported
  }
  VTime decorators = artifact.module_decorators(module)[:]
  pick(bootstrap.source_decorators(ast)): declaration {
    add(decorators, declaration)
  }
  return artifact.encode_module_with_decorators_report(combined, get(exported, 1), decorators)
}

func anys VTime bootstrap.extend_module(anys VTime encoded_module, anys VTime source) {
  return get(bootstrap.extend_module_report(encoded_module, source), 1)
}

func anys VTime bootstrap.library_exclusions(anys VTime library, anys VTime exclusions) {
  VTime symbols = []

  pick(exclusions): exclusion {
    if get(exclusion, 0) == library {
      add(symbols, get(exclusion, 1))
    }
  }

  return symbols
}

func anys VTime bootstrap.library_manifest(anys VTime includes, anys VTime exclusions) {
  VTime libraries = [["base", bootstrap.library_exclusions("base", exclusions)]]

  pick(includes): library {
    if library != "base" {
      add(libraries, [library, bootstrap.library_exclusions(library, exclusions)])
    }
  }

  return [linker.MANIFEST_MAGIC, libraries]
}

func anys VTime bootstrap.encode_loaded_with_composition_report(anys VTime loaded, anys VTime includes, anys VTime exclusions) {
  VTime manifested = artifact.with_library_manifest_report(loaded, bootstrap.library_manifest(includes, exclusions))

  if get(manifested, 0) != vm.FLOW_OK {
    return manifested
  }

  return artifact.encode_loaded_report(get(manifested, 1))
}

func anys VTime bootstrap.linked_artifact_with_module_report(anys VTime encoded_module, anys VTime source) {
  VTime module_report = bootstrap.load_module_report(encoded_module)

  if get(module_report, 0) != vm.FLOW_OK {
    return module_report
  }

  VTime module = get(module_report, 1)
  VTime ast = bootstrap.ast(source)
  VTime checked = checker.validate_report_with_symbols(ast, artifact.module_symbols(module))

  if get(checked, 0) != checker.STATUS_OK {
    return [vm.FLOW_FAIL, bootstrap.located_check_error_with_symbols(source, checked, artifact.module_symbols(module))]
  }

  VTime user_program = ir.compile_ast(get(checked, 1))

  if bootstrap.ir_has_error(user_program) {
    return [vm.FLOW_FAIL, bootstrap.ir_error(user_program)]
  }

  if checker.statements_have_main(ast) {
    add(user_program, [ir.OP_EXPR, [ir.EXPR_CALL, "std::main", []]])
  }

  VTime combined = artifact.module_program(module)[:]

  pick(user_program): instruction {
    add(combined, instruction)
  }

  VTime loaded = vm.load_ir_report(combined)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return bootstrap.encode_loaded_with_composition_report(get(loaded, 1), get(checked, 3), get(checked, 4))
}

func anys VTime bootstrap.linked_artifact_with_module(anys VTime encoded_module, anys VTime source) {
  return get(bootstrap.linked_artifact_with_module_report(encoded_module, source), 1)
}

func anys VTime bootstrap.named_library_index(anys VTime libraries, anys VTime name) {
  VTime index = 0

  while (index < len(libraries)) (-1) {
    if get(get(libraries, index), 0) == name {
      return index
    }

    index += 1
  }

  return NONE
}

func anys VTime bootstrap.decode_named_libraries_report(anys VTime encoded_libraries) {
  VTime libraries = []
  VTime catalog = []

  pick(encoded_libraries): encoded_library {
    if len(encoded_library) != 2 {
      return [vm.FLOW_FAIL, "invalid named library entry"]
    }

    VTime name = get(encoded_library, 0)

    if verifier.is_str(name) != true {
      return [vm.FLOW_FAIL, "invalid library name"]
    }

    if checker.composition_name_is_valid(name) != true {
      return [vm.FLOW_FAIL, join(["invalid library name `", name, "`"], "")]
    }

    if name == "base" {
      return [vm.FLOW_FAIL, "named library cannot replace `base`"]
    }

    if bootstrap.named_library_index(libraries, name) != NONE {
      return [vm.FLOW_FAIL, join(["duplicate library `", name, "`"], "")]
    }

    VTime module_report = bootstrap.load_module_report(get(encoded_library, 1))

    if get(module_report, 0) != vm.FLOW_OK {
      return [vm.FLOW_FAIL, join(["invalid library `", name, "`: ", get(module_report, 1)], "")]
    }

    VTime module = get(module_report, 1)
    add(libraries, [name, module])
    add(catalog, [name, artifact.module_symbols(module), artifact.module_decorators(module)])
  }

  return [vm.FLOW_OK, libraries, catalog]
}

func anys VTime bootstrap.symbols_for_program_report(anys VTime program, anys VTime checked_symbols, anys VTime local_class_symbols) {
  VTime symbols = []
  pick(artifact.program_symbols(program)): expected {
    VTime found = NONE
    pick(checked_symbols): symbol {
      if get(symbol, 0) == get(expected, 0) {
        found = symbol
      }
    }
    if found == NONE {
      return [vm.FLOW_FAIL, join(["missing checked module symbol `", get(expected, 0), "`"], "")]
    }
    add(symbols, found)
  }
  pick(local_class_symbols): symbol {
    add(symbols, symbol)
  }
  return [vm.FLOW_OK, symbols]
}

func anys VTime bootstrap.dependent_module_report(anys VTime encoded_libraries, anys VTime source) {
  VTime decoded = bootstrap.decode_named_libraries_report(encoded_libraries)
  if get(decoded, 0) != vm.FLOW_OK {
    return decoded
  }

  VTime catalog = get(decoded, 2)
  VTime ast = bootstrap.ast(source)
  VTime checked = checker.validate_report_with_library_symbols(ast, host.EXTERNAL_SYMBOLS, catalog)
  if get(checked, 0) != checker.STATUS_OK {
    return [vm.FLOW_FAIL, bootstrap.located_check_error_with_libraries(source, checked, host.EXTERNAL_SYMBOLS, catalog)]
  }

  VTime extension = ir.compile_ast(get(checked, 1))
  if bootstrap.ir_has_error(extension) {
    return [vm.FLOW_FAIL, bootstrap.ir_error(extension)]
  }

  VTime symbols_report = bootstrap.symbols_for_program_report(extension, get(checked, 2), get(checked, 6))
  if get(symbols_report, 0) != vm.FLOW_OK {
    return symbols_report
  }
  return artifact.encode_module_with_decorators_report(extension, get(symbols_report, 1), bootstrap.source_decorators(ast))
}

func anys VTime bootstrap.is_class_dispatch_name(anys VTime name) {
  VTime prefix = "aplclass.dispatch."
  if len(name) < len(prefix) {
    return false
  }
  return name[:len(prefix)] == prefix
}

func anys VTime bootstrap.dispatch_names(anys VTime program) {
  VTime names = []
  pick(program): instruction {
    if ir.opcode(instruction) == ir.OP_FUNC {
      VTime name = get(instruction, 1)
      if bootstrap.is_class_dispatch_name(name) {
        add(names, name)
      }
    }
  }
  return names
}

func anys VTime bootstrap.overlay_class_dispatch(anys VTime combined, anys VTime extension) {
  VTime replacements = bootstrap.dispatch_names(extension)
  if len(replacements) == 0 {
    VTime unchanged = combined[:]
    pick(extension): instruction {
      add(unchanged, instruction)
    }
    return unchanged
  }

  VTime result = []
  pick(combined): instruction {
    VTime replaced = false
    if ir.opcode(instruction) == ir.OP_FUNC {
      replaced = checker.value_exists(replacements, get(instruction, 1))
    }
    if replaced != true {
      add(result, instruction)
    }
  }
  pick(extension): instruction {
    add(result, instruction)
  }
  return result
}

func anys VTime bootstrap.linked_artifact_from_library_catalog_report(anys VTime base_program, anys VTime base_symbols, anys VTime libraries, anys VTime catalog, anys VTime source) {
  VTime ast = bootstrap.ast(source)
  VTime checked = checker.validate_report_with_library_symbols(ast, base_symbols, catalog)

  if get(checked, 0) != checker.STATUS_OK {
    return [vm.FLOW_FAIL, bootstrap.located_check_error_with_libraries(source, checked, base_symbols, catalog)]
  }

  VTime user_program = ir.compile_ast(get(checked, 1))

  if bootstrap.ir_has_error(user_program) {
    return [vm.FLOW_FAIL, bootstrap.ir_error(user_program)]
  }

  if checker.statements_have_main(ast) {
    add(user_program, [ir.OP_EXPR, [ir.EXPR_CALL, "std::main", []]])
  }

  VTime combined = base_program[:]

  # `libraries` is already dependency ordered by the host resolver.  Link the
  # complete closure, not only the names explicitly written in the program:
  # httpA, for example, needs net at runtime even when the source says only
  # `include >> httpA`.
  pick(libraries): library {
    VTime library_name = get(library, 0)
    if library_name != "base" {
      combined = bootstrap.overlay_class_dispatch(combined, artifact.module_program(get(library, 1)))
    }
  }

  combined = bootstrap.overlay_class_dispatch(combined, user_program)

  VTime loaded = vm.load_ir_report(combined)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return bootstrap.encode_loaded_with_composition_report(get(loaded, 1), get(checked, 3), get(checked, 4))
}

func anys VTime bootstrap.linked_artifact_with_libraries_report(anys VTime base_source, anys VTime encoded_libraries, anys VTime source) {
  VTime base = bootstrap.compile_without_host_symbols_report(base_source)

  if get(base, 0) != vm.FLOW_OK {
    return base
  }

  VTime decoded = bootstrap.decode_named_libraries_report(encoded_libraries)

  if get(decoded, 0) != vm.FLOW_OK {
    return decoded
  }

  return bootstrap.linked_artifact_from_library_catalog_report(get(base, 1), get(base, 2), get(decoded, 1), get(decoded, 2), source)
}

func anys VTime bootstrap.linked_artifact_with_libraries(anys VTime base_source, anys VTime encoded_libraries, anys VTime source) {
  return get(bootstrap.linked_artifact_with_libraries_report(base_source, encoded_libraries, source), 1)
}

func anys VTime bootstrap.linked_artifact_with_module_and_libraries_report(anys VTime encoded_base_module, anys VTime encoded_libraries, anys VTime source) {
  VTime base_report = bootstrap.load_module_report(encoded_base_module)

  if get(base_report, 0) != vm.FLOW_OK {
    return base_report
  }

  VTime decoded = bootstrap.decode_named_libraries_report(encoded_libraries)

  if get(decoded, 0) != vm.FLOW_OK {
    return decoded
  }

  VTime base = get(base_report, 1)
  return bootstrap.linked_artifact_from_library_catalog_report(artifact.module_program(base), artifact.module_symbols(base), get(decoded, 1), get(decoded, 2), source)
}

func anys VTime bootstrap.linked_artifact_with_module_and_libraries(anys VTime encoded_base_module, anys VTime encoded_libraries, anys VTime source) {
  return get(bootstrap.linked_artifact_with_module_and_libraries_report(encoded_base_module, encoded_libraries, source), 1)
}

func anys VTime bootstrap.artifact_report(anys VTime source) {
  VTime compiled = bootstrap.compile_report(source)

  if get(compiled, 0) != vm.FLOW_OK {
    return compiled
  }

  return [vm.FLOW_OK, join(["APLIR1:", str(get(compiled, 1))], "")]
}

func anys VTime bootstrap.artifact(anys VTime source) {
  return get(bootstrap.artifact_report(source), 1)
}

func anys VTime bootstrap.artifact_image_report(anys VTime source) {
  VTime compiled = bootstrap.compile_report(source)

  if get(compiled, 0) != vm.FLOW_OK {
    return compiled
  }

  return [vm.FLOW_OK, ["APLIR1", get(compiled, 1)]]
}

func anys VTime bootstrap.artifact_image(anys VTime source) {
  return get(bootstrap.artifact_image_report(source), 1)
}

func anys VTime bootstrap.artifact_image_is_valid(anys VTime image) {
  if len(image) < 2 {
    return false
  }

  return get(image, 0) == "APLIR1"
}

func anys VTime bootstrap.run_artifact_image(anys VTime image) {
  return get(bootstrap.run_artifact_image_report(image), 1)
}

func anys VTime bootstrap.run_artifact_image_report(anys VTime image) {
  VTime loaded = bootstrap.load_artifact_image_report(image)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return bootstrap.run_loaded_image_report(get(loaded, 1))
}

func anys VTime bootstrap.run_artifact_image_with_input(anys VTime image, anys VTime inputs) {
  return get(bootstrap.run_artifact_image_with_input_report(image, inputs), 1)
}

func anys VTime bootstrap.run_artifact_image_with_input_report(anys VTime image, anys VTime inputs) {
  VTime loaded = bootstrap.load_artifact_image_report(image)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return bootstrap.run_loaded_image_with_input_report(get(loaded, 1), inputs)
}

func anys VTime bootstrap.load_artifact_image_report(anys VTime image) {
  if bootstrap.artifact_image_is_valid(image) != true {
    return [vm.FLOW_FAIL, ["invalid artifact image"]]
  }

  return vm.load_ir_report(get(image, 1))
}

func anys VTime bootstrap.load_artifact_image(anys VTime image) {
  return get(bootstrap.load_artifact_image_report(image), 1)
}

func anys VTime bootstrap.loaded_image_with_composition_report(anys VTime source) {
  VTime compiled = bootstrap.compile_with_symbols_report(source)

  if get(compiled, 0) != vm.FLOW_OK {
    return compiled
  }

  VTime loaded = vm.load_ir_report(get(compiled, 1))

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return [vm.FLOW_OK, get(loaded, 1), get(compiled, 3), get(compiled, 4)]
}

func anys VTime bootstrap.loaded_image_report(anys VTime source) {
  VTime loaded = bootstrap.loaded_image_with_composition_report(source)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return [vm.FLOW_OK, get(loaded, 1)]
}

func anys VTime bootstrap.loaded_image(anys VTime source) {
  return get(bootstrap.loaded_image_report(source), 1)
}

func anys VTime bootstrap.linked_artifact_report(anys VTime source) {
  VTime loaded = bootstrap.loaded_image_with_composition_report(source)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return bootstrap.encode_loaded_with_composition_report(get(loaded, 1), get(loaded, 2), get(loaded, 3))
}

func anys VTime bootstrap.linked_artifact(anys VTime source) {
  return get(bootstrap.linked_artifact_report(source), 1)
}

func anys VTime bootstrap.load_linked_artifact_report(anys VTime encoded) {
  return artifact.decode_loaded_report(encoded)
}

func anys VTime bootstrap.load_linked_artifact(anys VTime encoded) {
  return get(bootstrap.load_linked_artifact_report(encoded), 1)
}

func anys VTime bootstrap.linked_artifact_manifest_report(anys VTime encoded) {
  VTime loaded = bootstrap.load_linked_artifact_report(encoded)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return [vm.FLOW_OK, artifact.loaded_library_manifest(get(loaded, 1))]
}

func anys VTime bootstrap.linked_artifact_manifest(anys VTime encoded) {
  return get(bootstrap.linked_artifact_manifest_report(encoded), 1)
}

func anys VTime bootstrap.run_linked_artifact_report(anys VTime encoded) {
  VTime loaded = bootstrap.load_linked_artifact_report(encoded)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return bootstrap.run_loaded_image_report(get(loaded, 1))
}

func anys VTime bootstrap.run_linked_artifact(anys VTime encoded) {
  return get(bootstrap.run_linked_artifact_report(encoded), 1)
}

func anys VTime bootstrap.run_linked_artifact_with_input_report(anys VTime encoded, anys VTime inputs) {
  VTime loaded = bootstrap.load_linked_artifact_report(encoded)

  if get(loaded, 0) != vm.FLOW_OK {
    return loaded
  }

  return bootstrap.run_loaded_image_with_input_report(get(loaded, 1), inputs)
}

func anys VTime bootstrap.run_linked_artifact_with_input(anys VTime encoded, anys VTime inputs) {
  return get(bootstrap.run_linked_artifact_with_input_report(encoded, inputs), 1)
}

func anys VTime bootstrap.run_loaded_image(anys VTime loaded) {
  return get(bootstrap.run_loaded_image_report(loaded), 1)
}

func anys VTime bootstrap.run_loaded_image_report(anys VTime loaded) {
  return vm.run_loaded_report(loaded)
}

func anys VTime bootstrap.run_loaded_image_with_input(anys VTime loaded, anys VTime inputs) {
  return get(bootstrap.run_loaded_image_with_input_report(loaded, inputs), 1)
}

func anys VTime bootstrap.run_loaded_image_with_input_report(anys VTime loaded, anys VTime inputs) {
  return vm.run_loaded_with_input_report(loaded, inputs)
}

func anys VTime bootstrap.run_loaded_image_with_bound_input_report(anys VTime loaded, anys VTime inputs, anys VTime input_arguments) {
  return vm.run_loaded_with_bound_input_report(loaded, inputs, input_arguments)
}

# Command-line input binding belongs to the APL launch layer.  The host only
# transports raw flag/value pairs; this function owns validation, duplicate
# detection, and conversion of numbered flags to input slots.
func anys VTime bootstrap.input_flag_name_is_digits(anys VTime name) {
  if len(name) == 0 {
    return false
  }

  pick(name): character {
    VTime code = ord(character)
    if (code < 48) or (code > 57) {
      return false
    }
  }

  return true
}

func anys VTime bootstrap.input_flag_name_is_identifier(anys VTime name) {
  if len(name) == 0 {
    return false
  }

  VTime first = ord(name[0])
  if (first != 95) and (((first < 65) or (first > 90)) and ((first < 97) or (first > 122))) {
    return false
  }

  VTime index = 1
  while (index < len(name)) (-1) {
    VTime code = ord(name[index])
    if code != 95 {
      if ((code < 48) or (code > 57)) and ((code < 65) or (code > 90)) and ((code < 97) or (code > 122)) {
        return false
      }
    }
    index += 1
  }

  return true
}

func anys VTime bootstrap.input_flag_is_duplicate(anys VTime pairs, anys VTime key) {
  pick(pairs): pair {
    if get(pair, 0) == key {
      return true
    }
  }

  return false
}

func anys VTime bootstrap.parse_input_arguments_report(anys VTime raw_pairs) {
  VTime pairs = []

  pick(raw_pairs): raw_pair {
    VTime flag = get(raw_pair, 0)
    VTime value = get(raw_pair, 1)

    if (len(flag) < 2) or (flag[0] != "-") {
      return [vm.FLOW_FAIL, join(["input argument error: expected an input flag such as `-1` or `-name`, got `", flag, "`"], "")]
    }

    VTime name = flag[1:]
    if bootstrap.input_flag_name_is_digits(name) {
      VTime slot = int(name)
      if (slot == NONE) or (slot <= 0) {
        return [vm.FLOW_FAIL, join(["input argument error: invalid numbered input flag `", flag, "`"], "")]
      }
      if bootstrap.input_flag_is_duplicate(pairs, slot) {
        return [vm.FLOW_FAIL, join(["input argument error: duplicate input flag `", flag, "`"], "")]
      }
      add(pairs, [slot, value])
    } else {
      if bootstrap.input_flag_name_is_identifier(name) != true {
        return [vm.FLOW_FAIL, join(["input argument error: invalid input flag `", flag, "`"], "")]
      }
      if bootstrap.input_flag_is_duplicate(pairs, name) {
        return [vm.FLOW_FAIL, join(["input argument error: duplicate input flag `", flag, "`"], "")]
      }
      add(pairs, [name, value])
    }
  }

  return [vm.FLOW_OK, pairs]
}

func anys VTime bootstrap.run(anys VTime source) {
  return get(bootstrap.run_report(source), 1)
}

func anys VTime bootstrap.run_report(anys VTime source) {
  VTime loaded = bootstrap.loaded_image_report(source)

  if get(loaded, 0) != vm.FLOW_OK {
    return [get(loaded, 0), [get(loaded, 1)]]
  }

  return bootstrap.run_loaded_image_report(get(loaded, 1))
}

func anys VTime bootstrap.run_with_input(anys VTime source, anys VTime inputs) {
  return get(bootstrap.run_with_input_report(source, inputs), 1)
}

func anys VTime bootstrap.run_with_input_report(anys VTime source, anys VTime inputs) {
  VTime loaded = bootstrap.loaded_image_report(source)

  if get(loaded, 0) != vm.FLOW_OK {
    return [get(loaded, 0), [get(loaded, 1)]]
  }

  return bootstrap.run_loaded_image_with_input_report(get(loaded, 1), inputs)
}
