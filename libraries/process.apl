# Portable synchronous process execution.
# The result is [exit_code, stdout, stderr]. An exit code of -1 means the
# child could not provide a platform exit status. Arguments and captured text
# stay public; secret values are rejected by the runtime before spawning.

func anys VTime proc.run(AVStr program, List arguments, AVStr payload, AVStr working_directory) {
  return host::process_run(program, arguments, payload, working_directory)
}
