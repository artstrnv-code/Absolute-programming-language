include >> fs
include >> winABS

func AVStr abs.quote(AVStr value) {
  return std::join(["\"", value, "\""], "")
}

func AVBool abs.mkdir(AVStr path) {
  if fs::exists(path) {
    return true
  }
  VTime wide = winABS::wide_ptr(path)
  if wide == NONE {
    return false
  }
  return kernel32::CreateDirectoryW(wide, 0)
}

func AVBool abs.copy(AVStr source, AVStr target) {
  VTime from = winABS::wide_ptr(source)
  VTime to = winABS::wide_ptr(target)
  if (from == NONE) or (to == NONE) {
    return false
  }
  return kernel32::CopyFileW(from, to, false)
}

func AVBool abs.valid_name(AVStr name) {
  if std::len(name) == 0 {
    return false
  }
  if std::contains("0123456789", name[0]) {
    return false
  }
  pick (name): ch {
    if std::contains("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_", ch) != true {
      return false
    }
  }
  return true
}

func AVStr abs.trim(AVStr text) {
  AVInt left = 0
  AVInt right = std::len(text)
  while (left < right) (-1) {
    if std::contains(" \t\r\n", text[left]) != true {
      break
    }
    left += 1
  }
  while (right > left) (-1) {
    if std::contains(" \t\r\n", text[right - 1]) != true {
      break
    }
    right -= 1
  }
  return text[left:right]
}

func AVStr abs.setting(AVStr key) {
  VTime content = fs::read("abs.toml")
  if content == NONE {
    return ""
  }
  pick (std::split(content, "\n")): line {
    VTime parts = std::split(line, "=")
    if std::len(parts) == 2 {
      if abs.trim(parts[0]) == key {
        VTime value = abs.trim(parts[1])
        if (std::len(value) >= 2) and (value[0] == "\"") {
          AVInt end = std::len(value) - 1
          return value[1:end]
        }
      }
    }
  }
  return ""
}

func AVStr abs.stem(AVStr path) {
  VTime parts = std::split(std::join(std::split(path, "\\"), "/"), "/")
  AVInt last = std::len(parts) - 1
  VTime filename = parts[last]
  VTime dotted = std::split(filename, ".")
  return dotted[0]
}

func AVInt abs.invoke(AVStr line) {
  ProcessHandle child = ProcessHandle()
  if child.start("", line) != true {
    out "ABS: could not start process\n"
    return 1
  }
  if child.wait(4294967295) != windows::WAIT_OBJECT_0 {
    child.close()
    return 1
  }
  VTime code = child.exit_code()
  child.close()
  if code == NONE {
    return 1
  }
  return std::int(code)
}

# Native APL currently treats a plain std::main return as success. ERR carries
# a nonzero process exit code to shells and build scripts.
func AVInt abs.finish(AVInt status) {
  if status != 0 {
    return(ERR=["ABS command failed"][status])
  }
  return 0
}

func AVInt abs.new_project(AVStr name) {
  if abs.valid_name(name) != true {
    out "ABS: invalid project name\n"
    return 2
  }
  if fs::exists(name) {
    out "ABS: destination exists\n"
    return 2
  }
  if (abs.mkdir(name) != true) or (abs.mkdir(std::join([name, "/src"], "")) != true) {
    return 1
  }
  VTime root = std::join([name, "/"], "")
  VTime config = std::join(["[project]\nname = \"", name, "\"\nentry = \"src/main.apl\"\nkind = \"exe\"\n"], "")
  if fs::write(std::join([root, "abs.toml"], ""), config) != true {
    return 1
  }
  if fs::write(std::join([root, ".gitignore"], ""), "dist/\nbuild/\n*.aplmod\n") != true {
    return 1
  }
  if fs::write(std::join([root, "src/main.apl"], ""), "AVInt std::main() {\n  out \"Hello from APL!\\n\"\n  return 0\n}\n") != true {
    return 1
  }
  out "Created "
  out name
  out "\n"
  return 0
}

func AVInt abs.create_library(AVStr spec) {
  VTime parts = std::split(spec, "/")
  if std::len(parts) != 2 {
    out "ABS: expected libname/filename\n"
    return 2
  }
  VTime name = parts[0]
  VTime file = parts[1]
  if (abs.valid_name(name) != true) or (abs.valid_name(file) != true) {
    out "ABS: invalid library name\n"
    return 2
  }
  if fs::exists(name) {
    out "ABS: destination exists\n"
    return 2
  }
  if abs.mkdir(name) != true {
    return 1
  }
  VTime root = std::join([name, "/"], "")
  VTime config = std::join(["[project]\nname = \"", name, "\"\nentry = \"", file, ".apl\"\nkind = \"library\"\n"], "")
  VTime metadata = std::join(["format = 1\nname = \"", name, "\"\nnamespace = \"", name, "\"\ndescription = \"\"\ndependencies = []\n"], "")
  VTime source = std::join(["func anys VTime ", name, ".ready() {\n  return true\n}\n"], "")
  if fs::write(std::join([root, "abs.toml"], ""), config) != true {
    return 1
  }
  if fs::write(std::join([root, name, ".metadata.toml"], ""), metadata) != true {
    return 1
  }
  if fs::write(std::join([root, file, ".apl"], ""), source) != true {
    return 1
  }
  if fs::write(std::join([root, ".gitignore"], ""), "dist/\nbuild/\n*.aplmod\n") != true {
    return 1
  }
  out "Created library "
  out name
  out "\n"
  return 0
}

func AVInt abs.build(AVStr compiler, AVStr path, AVStr kind, AVBool release) {
  if fs::exists(path) != true {
    out "ABS: source file not found\n"
    return 2
  }
  if kind == "appimage" {
    out "ABS: AppImage backend is not available yet\n"
    return 2
  }
  if abs.mkdir("dist") != true {
    return 1
  }
  VTime name = abs.setting("name")
  if name == "" {
    name = abs.stem(path)
  }
  if kind == "library" {
    VTime library_target = std::join(["dist/", name, ".aplmod"], "")
    AVInt library_status = abs.invoke(std::join([abs.quote(compiler), " build-lib ", abs.quote(path), " ", abs.quote(library_target)], ""))
    if library_status != 0 {
      return library_status
    }
    VTime metadata = std::join([name, ".metadata.toml"], "")
    if fs::exists(metadata) {
      if abs.copy(metadata, std::join(["dist/", metadata], "")) != true {
        return 1
      }
    }
    return 0
  }
  if kind != "exe" {
    out "ABS: expected exe, library, or appimage\n"
    return 2
  }
  if abs.mkdir("build") != true {
    return 1
  }
  VTime work = "build/abs-native"
  # The runtime path may change when a portable APL package is moved. Cargo's
  # old lockfile can pin versions absent from the new package's vendor tree.
  VTime lockfile = std::join([work, "/Cargo.lock"], "")
  if fs::exists(lockfile) {
    if fs::remove(lockfile) != true {
      out "ABS: could not clear old native lockfile\n"
      return 1
    }
  }
  VTime compile_command = " compile-auto "
  VTime profile = "debug"
  if release {
    compile_command = " compile-auto-release "
    profile = "release"
  }
  VTime native_built = std::join([work, "/target/", profile, "/", abs.stem(path), "_compiled_native.exe"], "")
  VTime host_built = std::join([work, "/target/", profile, "/", abs.stem(path), "_compiled.exe"], "")
  if fs::exists(native_built) {
    if fs::remove(native_built) != true {
      out "ABS: could not clear old native executable\n"
      return 1
    }
  }
  if fs::exists(host_built) {
    if fs::remove(host_built) != true {
      out "ABS: could not clear old thread executable\n"
      return 1
    }
  }
  AVInt native_status = abs.invoke(std::join([abs.quote(compiler), compile_command, abs.quote(path), " ", abs.quote(work)], ""))
  if native_status != 0 {
    return native_status
  }
  VTime built = native_built
  if fs::exists(host_built) {
    built = host_built
  }
  VTime exe_target = std::join(["dist/", name, ".exe"], "")
  if release != true {
    exe_target = std::join(["build/", name, "-run.exe"], "")
  }
  if abs.copy(built, exe_target) != true {
    out "ABS: could not copy compiled executable\n"
    return 1
  }
  return 0
}

AVInt std::main() {
  VTime command = input
  VTime first = input
  VTime second = input
  VTime third = input
  VTime compiler = input
  if command == "hello" {
    out "world\n"
    return 0
  }
  if (command == "help") or (command == "--help") {
    out "Usage: abs hello|version|new <name>|create <lib/file>|check [file] [as library]|build [file] [as exe|library|appimage]|run [file]\n"
    return 0
  }
  if command == "version" {
    out "ABS 0.2.0-beta.1\n"
    return std::int(abs.finish(abs.invoke(std::join([abs.quote(compiler), " version"], ""))))
  }
  if command == "new" {
    return std::int(abs.finish(abs.new_project(first)))
  }
  if command == "create" {
    return std::int(abs.finish(abs.create_library(first)))
  }
  if command == "run" {
    VTime run_path = first
    if run_path == "" {
      run_path = abs.setting("entry")
    }
    if run_path == "" {
      out "ABS: source path required\n"
      return std::int(abs.finish(2))
    }
    AVInt status = abs.build(compiler, run_path, "exe", false)
    if status != 0 {
      return std::int(abs.finish(status))
    }
    VTime name = abs.setting("name")
    if name == "" {
      name = abs.stem(run_path)
    }
    return std::int(abs.finish(abs.invoke(abs.quote(std::join(["build/", name, "-run.exe"], "")))))
  }
  if (command == "check") or (command == "build") {
    VTime path = first
    if path == "" {
      path = abs.setting("entry")
    }
    VTime kind = "exe"
    if second == "as" {
      kind = third
    } else if first == "as" {
      path = abs.setting("entry")
      kind = second
    } else if second != "" {
      out "ABS: expected 'as <format>'\n"
      return std::int(abs.finish(2))
    } else if first == "" {
      VTime configured = abs.setting("kind")
      if configured != "" {
        kind = configured
      }
    }
    if path == "" {
      out "ABS: source path required\n"
      return std::int(abs.finish(2))
    }
    if kind == "libary" {
      kind = "library"
    }
    if command == "build" {
      AVInt build_status = abs.build(compiler, path, kind, true)
      if build_status == 0 {
        out "Built in dist/\n"
      }
      return std::int(abs.finish(build_status))
    }
    if kind == "library" {
      if abs.mkdir("build") != true {
        return std::int(abs.finish(1))
      }
      VTime temporary = "build/abs-check.aplmod"
      AVInt result = abs.invoke(std::join([abs.quote(compiler), " build-lib ", abs.quote(path), " ", abs.quote(temporary)], ""))
      if fs::exists(temporary) {
        fs::remove(temporary)
      }
      return std::int(abs.finish(result))
    }
    if kind == "exe" {
      return std::int(abs.finish(abs.invoke(std::join([abs.quote(compiler), " --check ", abs.quote(path)], ""))))
    }
    out "ABS: unsupported check format\n"
    return std::int(abs.finish(2))
  }
  out "Usage: abs hello|version|new <name>|create <lib/file>|check [file] [as library]|build [file] [as exe|library|appimage]|run [file]\n"
  return std::int(abs.finish(2))
}
