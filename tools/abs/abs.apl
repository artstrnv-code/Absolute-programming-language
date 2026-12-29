include >> fs
include >> process
include >> sys

func AVStr abs.quote(AVStr value) {
  return std::join(["\"", value, "\""], "")
}

func anys VTime abs.optional_argument(anys VTime value) {
  if value == "__ABS_EMPTY__" {
    return ""
  }
  return value
}

# ABS options intentionally read like a sentence instead of a POSIX flag
# list.  The launcher joins the tail after `as` into one argument, so this
# remains readable even when the caller does not quote every clause.
func anys VTime abs.parse_clauses(AVStr text) {
  List clauses = []
  pick (std::split(text, ",")): raw {
    AVStr clause = abs.trim(raw)
    if clause != "" {
      std::add(clauses, clause)
    }
  }
  return clauses
}

func AVStr abs.host_target() {
  if std::windows_available() {
    return "x86_64-pc-windows-msvc"
  }
  return "x86_64-unknown-linux-gnu"
}

# Return [status, release, all_warnings, target].  A nonzero status carries a
# human-readable diagnostic in slot 1.  Keeping this as a small value avoids
# adding a second parser or a hidden global state to the APL-owned tool.
func anys VTime abs.parse_options(List options, AVBool default_release) {
  AVBool release = default_release
  AVBool release_seen = false
  AVBool warnings_seen = false
  AVBool target_seen = false
  AVBool all_warnings = false
  AVStr target = ""
  pick (options): raw {
    AVStr option = abs.trim(raw)
    if option == "release" {
      if release_seen {
        return [2, "ABS: release was specified more than once"]
      }
      release = true
      release_seen = true
    } else if option == "debug" {
      if release_seen {
        return [2, "ABS: release and debug cannot be combined"]
      }
      release = false
      release_seen = true
    } else if (option == "all warnings") or (option == "warnings all") {
      if warnings_seen {
        return [2, "ABS: warnings policy was specified more than once"]
      }
      all_warnings = true
      warnings_seen = true
    } else if (option == "x86-64") or (option == "target x86-64") {
      if target_seen {
        return [2, "ABS: target was specified more than once"]
      }
      target = abs.host_target()
      target_seen = true
    } else if option != "" {
      return [2, std::join(["ABS: unknown option `", option, "`"], "")]
    }
  }
  return [0, release, all_warnings, target]
}

func AVBool abs.mkdir(AVStr path) {
  return fs::mkdir(path)
}

func AVBool abs.copy(AVStr source, AVStr target) {
  return fs::copy(source, target)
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
    content = fs::read("proj.meta.toml")
  }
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

func AVStr abs.extension(AVStr path) {
  VTime normalized = std::join(std::split(path, "\\"), "/")
  VTime parts = std::split(normalized, "/")
  if std::len(parts) == 0 {
    return ""
  }
  VTime filename = parts[std::len(parts) - 1]
  VTime dotted = std::split(filename, ".")
  if std::len(dotted) < 2 {
    return ""
  }
  return dotted[std::len(dotted) - 1]
}

func AVInt abs.invoke(AVStr program, List arguments) {
  VTime result = proc::run(program, arguments, "", "")
  if (result == NONE) or (std::len(result) < 1) {
    out "ABS: could not start process\n"
    return 1
  }
  return std::int(result[0])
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
  VTime config = std::join(["[project]\nname = \"", name, "\"\nversion = \"0.1.0\"\nentry = \"src/main.apl\"\n\n[build]\nkind = \"", abs.binary_kind(), "\"\n"], "")
  if fs::write(std::join([root, "proj.meta.toml"], ""), config) != true {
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

func AVStr abs.binary_kind() {
  if std::windows_available() {
    return "exe"
  }
  return "elf"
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
  VTime config = std::join(["[project]\nname = \"", name, "\"\nversion = \"0.1.0\"\nentry = \"", file, ".apl\"\n\n[build]\nkind = \"library\"\n"], "")
  VTime metadata = std::join(["format = 1\nname = \"", name, "\"\nnamespace = \"", name, "\"\ndescription = \"\"\ndependencies = []\n"], "")
  VTime source = std::join(["func anys VTime ", name, ".ready() {\n  return true\n}\n"], "")
  if fs::write(std::join([root, "proj.meta.toml"], ""), config) != true {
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

func AVInt abs.clean() {
  if fs::exists("build") {
    if fs::remove_all("build") != true {
      out "ABS: could not remove build/\n"
      return 1
    }
  }
  if fs::exists("dist") {
    if fs::remove_all("dist") != true {
      out "ABS: could not remove dist/\n"
      return 1
    }
  }
  out "Cleaned build/ and dist/\n"
  return 0
}

func AVInt abs.build(AVStr compiler, AVStr path, AVStr kind, AVBool release, List options) {
  if fs::exists(path) != true {
    out "ABS: source file not found\n"
    return 2
  }
  VTime parsed_options = abs.parse_options(options, release)
  if std::int(std::get(parsed_options, 0)) != 0 {
    out std::get(parsed_options, 1)
    out "\n"
    return 2
  }
  release = std::get(parsed_options, 1)
  AVBool all_warnings = std::get(parsed_options, 2)
  AVStr target = std::get(parsed_options, 3)
  if all_warnings {
    # APL diagnostics and Cargo warnings are emitted by default.  Keep the
    # explicit clause stable for the richer warning policy planned later.
    out "ABS: all warnings enabled\n"
  }
  if target == "" {
    target = abs.host_target()
  }
  AVBool appimage = kind == "appimage"
  AVBool windows = std::windows_available()
  VTime appimagetool = ""
  if appimage {
    kind = "elf"
    if windows {
      out "ABS: AppImage builds require a Linux host\n"
      return 2
    }
    appimagetool = sys::env("APPIMAGETOOL")
    if (appimagetool == NONE) or (appimagetool == "") {
      VTime lookup = proc::run("sh", ["-c", "command -v appimagetool"], "", "")
      if (lookup == NONE) or (std::get(lookup, 0) != 0) {
        out "ABS: appimagetool was not found or is not executable\n"
        out "ABS: install appimagetool or set APPIMAGETOOL to its executable path\n"
        return 2
      }
      appimagetool = abs.trim(std::get(lookup, 1))
    } else if fs::exists(appimagetool) != true {
      out "ABS: APPIMAGETOOL does not point to an executable\n"
      return 2
    }
    VTime tool_check = proc::run(appimagetool, ["--version"], "", "")
    if (tool_check == NONE) or (std::get(tool_check, 0) != 0) {
      out "ABS: appimagetool was not found or is not executable\n"
      out "ABS: install appimagetool or set APPIMAGETOOL to its executable path\n"
      return 2
    }
  }
  if abs.mkdir("dist") != true {
    return 1
  }
  VTime name = abs.setting("name")
  if name == "" {
    name = abs.stem(path)
  }
  if kind == "library" {
    if target != abs.host_target() {
      out "ABS: library target must match the current host\n"
      return 2
    }
    VTime library_target = std::join(["dist/", name, ".aplmod"], "")
    AVInt library_status = abs.invoke(compiler, ["build-lib", path, library_target])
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
  if (kind == "exe") and (windows != true) {
    out "ABS: Linux builds use 'as elf' (the output is an ELF executable)\n"
    return 2
  }
  if (kind == "elf") and windows {
    out "ABS: Windows builds use 'as exe' (the output is a Windows executable)\n"
    return 2
  }
  if (kind != "exe") and (kind != "elf") {
    out "ABS: expected exe, elf, library, or appimage\n"
    return 2
  }
  if target != abs.host_target() {
    out "ABS: target must match the current x86-64 host\n"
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
  VTime compile_command = "compile-auto"
  VTime profile = "debug"
  if release {
    compile_command = "compile-auto-release"
    profile = "release"
  }
  VTime suffix = ".exe"
  if std::windows_available() != true {
    suffix = ""
  }
  VTime target_prefix = "target/"
  if std::windows_available() != true {
    target_prefix = "target/x86_64-unknown-linux-gnu/"
  }
  VTime native_built = std::join([work, "/", target_prefix, profile, "/", abs.stem(path), "_compiled_native", suffix], "")
  VTime host_built = std::join([work, "/", target_prefix, profile, "/", abs.stem(path), "_compiled", suffix], "")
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
  VTime compile_args = [compile_command, path, work, target]
  AVInt native_status = abs.invoke(compiler, compile_args)
  if native_status != 0 {
    return native_status
  }
  VTime built = native_built
  if fs::exists(host_built) {
    built = host_built
  }
  VTime exe_target = std::join(["dist/", name, suffix], "")
  if release != true {
    exe_target = std::join(["build/", name, "-run", suffix], "")
  }
  if abs.copy(built, exe_target) != true {
    out "ABS: could not copy compiled executable\n"
    return 1
  }
  if appimage {
    VTime appdir = std::join(["build/", name, ".AppDir"], "")
    if fs::exists(appdir) {
      if fs::remove_all(appdir) != true {
        out "ABS: could not clear old AppDir\n"
        return 1
      }
    }
    VTime bin_dir = std::join([appdir, "/usr/bin"], "")
    VTime desktop_dir = std::join([appdir, "/usr/share/applications"], "")
    if (fs::mkdir(bin_dir) != true) or (fs::mkdir(desktop_dir) != true) {
      out "ABS: could not create AppDir\n"
      return 1
    }
    VTime app_binary = std::join([bin_dir, "/", name], "")
    if abs.copy(built, app_binary) != true {
      out "ABS: could not stage AppDir executable\n"
      return 1
    }
    VTime desktop = std::join(["[Desktop Entry]\nType=Application\nName=", name, "\nExec=", name, "\nIcon=", name, "\nCategories=Development;\n"], "")
    VTime desktop_path = std::join([appdir, "/", name, ".desktop"], "")
    if (fs::write(std::join([desktop_dir, "/", name, ".desktop"], ""), desktop) != true) or (fs::write(desktop_path, desktop) != true) {
      out "ABS: could not write AppDir desktop entry\n"
      return 1
    }
    VTime icon_path = abs.setting("icon")
    if icon_path != "" {
      if fs::exists(icon_path) != true {
        out "ABS: AppImage icon was not found\n"
        return 2
      }
      VTime icon_extension = abs.extension(icon_path)
      if (icon_extension != "png") and (icon_extension != "svg") {
        out "ABS: AppImage icon must be a .png or .svg file\n"
        return 2
      }
      VTime staged_icon = std::join([appdir, "/", name, ".", icon_extension], "")
      if abs.copy(icon_path, staged_icon) != true {
        out "ABS: could not stage AppImage icon\n"
        return 1
      }
    }
    VTime app_run = std::join([appdir, "/AppRun"], "")
    VTime app_run_source = std::join(["#!/bin/sh\nAPPDIR=$(dirname \"$0\")\nexec \"$APPDIR/usr/bin/", name, "\" \"$@\"\n"], "")
    if fs::write(app_run, app_run_source) != true {
      out "ABS: could not write AppRun\n"
      return 1
    }
    VTime chmod_result = proc::run("chmod", ["+x", app_run], "", "")
    if (chmod_result == NONE) or (std::get(chmod_result, 0) != 0) {
      out "ABS: could not mark AppRun executable\n"
      return 1
    }
    VTime appimage_target = std::join(["dist/", name, "-x86_64.AppImage"], "")
    VTime result = proc::run(appimagetool, [appdir, appimage_target], "", "")
    if (result == NONE) or (std::get(result, 0) != 0) {
      out "ABS: appimagetool was not found or failed\n"
      out "ABS: install appimagetool or set APPIMAGETOOL to its executable path\n"
      return 2
    }
    out "Built AppImage in dist/\n"
  }
  return 0
}

AVInt std::main() {
  VTime command = input
  VTime first = abs.optional_argument(input)
  VTime second = abs.optional_argument(input)
  VTime third = abs.optional_argument(input)
  VTime compiler = input
  if command == "hello" {
    out "world\n"
    return 0
  }
  if (command == "help") or (command == "--help") {
    out "Usage: abs hello|version|new <name>|create <lib/file>|check [file] as <format>, <options>|build [file] as <format>, <options>|run [file]|clean\n"
    out "Options: release, debug, all warnings, target x86-64\n"
    return 0
  }
  if command == "version" {
    out "ABS 0.2.0-beta.1\n"
    return std::int(abs.finish(abs.invoke(compiler, ["version"])))
  }
  if command == "new" {
    return std::int(abs.finish(abs.new_project(first)))
  }
  if command == "create" {
    return std::int(abs.finish(abs.create_library(first)))
  }
  if command == "clean" {
    return std::int(abs.finish(abs.clean()))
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
    AVInt status = abs.build(compiler, run_path, abs.binary_kind(), false, [])
    if status != 0 {
      return std::int(abs.finish(status))
    }
    VTime name = abs.setting("name")
    if name == "" {
      name = abs.stem(run_path)
    }
    VTime suffix = ".exe"
    if std::windows_available() != true {
      suffix = ""
    }
    return std::int(abs.finish(abs.invoke(std::join(["build/", name, "-run", suffix], ""), [])))
  }
  if (command == "check") or (command == "build") {
    VTime path = first
    if path == "" {
      path = abs.setting("entry")
    }
    VTime kind = abs.binary_kind()
    VTime request = ""
    if second == "as" {
      request = third
    } else if first == "as" {
      path = abs.setting("entry")
      request = std::join([second, third], ",")
    } else if second != "" {
      out "ABS: expected 'as <format>'\n"
      return std::int(abs.finish(2))
    } else if first == "" {
      VTime configured = abs.setting("kind")
      if configured != "" {
        kind = configured
      }
    }
    VTime clauses = abs.parse_clauses(request)
    VTime options = []
    if std::len(clauses) > 0 {
      kind = std::get(clauses, 0)
      AVInt clause_index = 1
      while (clause_index < std::len(clauses)) (-1) {
        std::add(options, std::get(clauses, clause_index))
        clause_index += 1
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
      AVInt build_status = abs.build(compiler, path, kind, true, options)
      if build_status == 0 {
        out "Built in dist/\n"
      }
      return std::int(abs.finish(build_status))
    }
    if kind == "library" {
      VTime parsed_options = abs.parse_options(options, false)
      if std::int(std::get(parsed_options, 0)) != 0 {
        out std::get(parsed_options, 1)
        out "\n"
        return std::int(abs.finish(2))
      }
      if std::get(parsed_options, 2) {
        out "ABS: all warnings enabled\n"
      }
      if abs.mkdir("build") != true {
        return std::int(abs.finish(1))
      }
      VTime temporary = "build/abs-check.aplmod"
      AVInt result = abs.invoke(compiler, ["build-lib", path, temporary])
      if fs::exists(temporary) {
        fs::remove(temporary)
      }
      return std::int(abs.finish(result))
    }
    VTime parsed_options = abs.parse_options(options, false)
    if std::int(std::get(parsed_options, 0)) != 0 {
      out std::get(parsed_options, 1)
      out "\n"
      return std::int(abs.finish(2))
    }
    if std::get(parsed_options, 2) {
      out "ABS: all warnings enabled\n"
    }
    if (kind == "exe") and (std::windows_available() != true) {
      out "ABS: Linux checks use 'as elf'\n"
      return std::int(abs.finish(2))
    }
    if (kind == "elf") and (std::windows_available()) {
      out "ABS: Windows checks use 'as exe'\n"
      return std::int(abs.finish(2))
    }
    if (kind == "exe") or (kind == "elf") {
      return std::int(abs.finish(abs.invoke(compiler, ["--check", path])))
    }
    out "ABS: unsupported check format\n"
    return std::int(abs.finish(2))
  }
  out "Usage: abs hello|version|new <name>|create <lib/file>|check [file] as <format>, <options>|build [file] as <format>, <options>|run [file]|clean\n"
  return std::int(abs.finish(2))
}
