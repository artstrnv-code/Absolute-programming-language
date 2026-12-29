# APL launch boundary.
#
# The host supplies the encoded image, stdin lines, and raw command-line
# pairs.  Validation, binding, status framing, and output ordering stay in
# APL so every target can share the same launch policy.

func anys VTime launch.fail_report(anys VTime report) {
  fail get(report, 1)
}

func anys VTime launch.fail_message(anys VTime message) {
  fail message
}

func anys VTime launch.read_input_lines(anys VTime count) {
  VTime values = []
  VTime index = 0
  while (index < count) (-1) {
    add(values, input)
    index += 1
  }
  return values
}

func anys VTime launch.read_raw_arguments(anys VTime count) {
  VTime pairs = []
  VTime index = 0
  while (index < count) (-1) {
    VTime flag = input
    VTime value = input
    add(pairs, [flag, value])
    index += 1
  }
  return pairs
}

func anys VTime launch.emit_run_report(anys VTime status, anys VTime code, anys VTime output) {
  out "APLRUN2:"
  out status
  out ":"
  if code != NONE {
    out code
  }
  out ":"
  out len(output)
  out ":"

  pick(output): item {
    out len(item)
    out ":"
    out item
  }

  stop
}

func anys VTime launch.run_linked_report(anys VTime encoded, anys VTime inputs, anys VTime raw_arguments) {
  VTime loaded_report = bootstrap.load_linked_artifact_report(encoded)

  if get(loaded_report, 0) != vm.FLOW_OK {
    launch.emit_run_report(vm.FLOW_FAIL, NONE, [get(loaded_report, 1)])
  }

  VTime argument_report = bootstrap.parse_input_arguments_report(raw_arguments)
  if get(argument_report, 0) != vm.FLOW_OK {
    launch.emit_run_report(vm.FLOW_FAIL, NONE, [get(argument_report, 1)])
  }

  VTime run_report = bootstrap.run_loaded_image_with_bound_input_report(
    get(loaded_report, 1),
    inputs,
    get(argument_report, 1)
  )
  VTime output = get(run_report, 1)
  VTime status = get(run_report, 0)
  VTime code = NONE

  if len(status) >= 4 {
    if status[0:4] == "ERR:" {
      code = int(status[4:])
      status = vm.FLOW_FAIL
    }
  }

  launch.emit_run_report(status, code, output)
}

# The caller has already passed the APL input validator.  This variant keeps
# the normalized `[slot_or_name, value]` pairs intact and is used by generated
# linked launchers so they do not re-implement flag semantics in Rust.
func anys VTime launch.run_linked_bound_report(anys VTime encoded, anys VTime inputs, anys VTime input_arguments) {
  VTime loaded_report = bootstrap.load_linked_artifact_report(encoded)

  if get(loaded_report, 0) != vm.FLOW_OK {
    launch.emit_run_report(vm.FLOW_FAIL, NONE, [get(loaded_report, 1)])
  }

  VTime run_report = bootstrap.run_loaded_image_with_bound_input_report(
    get(loaded_report, 1),
    inputs,
    input_arguments
  )
  VTime output = get(run_report, 1)
  VTime status = get(run_report, 0)
  VTime code = NONE

  if len(status) >= 4 {
    if status[0:4] == "ERR:" {
      code = int(status[4:])
      status = vm.FLOW_FAIL
    }
  }

  launch.emit_run_report(status, code, output)
}

func anys VTime launch.run_linked_from_transport(anys VTime encoded, anys VTime input_count) {
  VTime inputs = launch.read_input_lines(input_count)
  VTime raw_argument_count = int(input)
  if (raw_argument_count == NONE) or (raw_argument_count < 0) {
    launch.emit_run_report(vm.FLOW_FAIL, NONE, ["input argument error: invalid argument transport"])
  }
  if (raw_argument_count % 2) != 0 {
    launch.emit_run_report(vm.FLOW_FAIL, NONE, ["input argument error: every input flag requires a value"])
  }
  VTime raw_arguments = launch.read_raw_arguments(raw_argument_count / 2)
  launch.run_linked_report(encoded, inputs, raw_arguments)
}
