use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

struct TestProject {
    root: PathBuf,
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "windows", target_os = "linux")
))]
fn compile_native_builds_and_runs_a_real_host_executable() {
    let project = TestProject::new();
    let library_source = project.path("math.apl");
    let library_artifact = project.path("libraries").join("math.aplmod");
    let main = project.path("native.apl");
    let package = project.path("native_package");
    fs::write(
        &library_source,
        "func anys VTime math.internal(anys VTime value) {\n  return value + 1\n}\nfunc anys VTime math.answer() {\n  return math.internal(41)\n}",
    )
    .unwrap();
    let emitted = apl()
        .arg("emit-module")
        .arg(&library_source)
        .arg(&library_artifact)
        .output()
        .unwrap();
    assert!(
        emitted.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted.stderr)
    );
    fs::write(
        &main,
        r#"include >> math
exclude "internal" << math
using namespace std
func anys VTime plus(anys VTime left, anys VTime right) {
  return left + right
}
AVInt std::main() {
AVInt value = input
ASVStr hidden = secret input
AVBool unchanged = value =self=
AVStr type_name = ""
AVStr protection_name = ""
type_name, protection_name = info(value)
List items = [1, 2]
add(items, 3)
VTime last = pop(items)
AVInt counter = 0
while (counter < 3) (5) {
  counter += 1
  if counter == 2 {
    continue
  }
}
match counter {
  case 1, 2 {
    out "bad-match"
  }
  case 3..4 {
    out ":match"
  }
  case default {
    out "bad-default"
  }
}
while (false) (1) {
  out "bad-body"
} limit {
  out "bad-limit"
} else {
  out ":else"
}
while (true) (1) {
} limit {
  out ":limit"
} else {
  out "bad-else"
}
if unchanged {
  out "ok:"
} else {
  fail "self changed"
}
pick("AP"): ch {
  out ch
}
out ":"
out counter
out ":"
out plus(value, last)
out ":"
out items[::-1]
out ":"
out type_name
out ":"
out protection_name
out ":"
out join(split("a,b", ","), "|")
out ":"
out contains("APL", "PL")
out ":"
out pow(3, 3)
out ":"
out char(ord("Z"))
out ":"
out get(items, 0)
out ":"
out len(items)
out ":"
out int("8")
out ":"
out float("2.5")
out ":"
out bool("true")
out ":"
out str(9)
out ":"
out bytes("A")
out ":"
out json("42")
out ":"
out math::answer()
secretup(value)
stop
return 0
}
"#,
    )
    .unwrap();

    let compiled = apl()
        .arg("compile-native")
        .arg(&main)
        .arg(&package)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

    let executable = package.join("target").join("debug").join(format!(
        "native_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));
    assert!(executable.is_file(), "{}", executable.display());
    fs::remove_file(&library_artifact).unwrap();

    let mut child = Command::new(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"4\nhidden\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        ":match:else:limitok:AP:3:7:[2, 1]:Int:AV:a|b:true:27:Z:1:2:8:2.5:true:9:[65]:42:42"
    );
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "windows", target_os = "linux")
))]
fn native_error_return_preserves_message_and_exit_code() {
    let project = TestProject::new();
    let main = project.path("native_error.apl");
    let package = project.path("native_error_package");
    fs::write(
        &main,
        r#"func anys VTime abort() {
  return(ERR=["boom"][7])
}
AVInt std::main() {
  abort()
  return 0
}
"#,
    )
    .unwrap();

    let compiled = apl()
        .arg("compile-native")
        .arg(&main)
        .arg(&package)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

    let executable = package.join("target").join("debug").join(format!(
        "native_error_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));
    let output = Command::new(executable).output().unwrap();
    assert_eq!(output.status.code(), Some(7));
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "boom\n");
}

#[test]
#[cfg(all(target_arch = "x86_64", any(target_os = "windows", target_os = "linux")))]
fn native_typed_locals_survive_calls_with_matching_names() {
    let project = TestProject::new();
    let source = project.path("local_scopes.apl");
    let package = project.path("native_scopes");
    fs::write(
        &source,
        r#"func AVStr manifest_field() {
  AVStr key = "version"
  return key
}
AVInt std::main() {
  AVStr key = "alpha"
  AVStr field = manifest_field()
  out key
  out ":"
  out field
  return 0
}"#,
    )
    .unwrap();

    let portable = apl().arg("run").arg(&source).output().unwrap();
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "alpha:version");

    let compiled = apl()
        .arg("compile-native")
        .arg(&source)
        .arg(&package)
        .env("CARGO_TARGET_DIR", project.path("cargo-cache"))
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let executable = package.join("target/debug").join(format!(
        "local_scopes_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));
    let output = Command::new(executable).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "alpha:version");
}

#[test]
#[cfg(all(target_arch = "x86_64", any(target_os = "windows", target_os = "linux")))]
fn bounded_visible_int_matches_portable_and_compiled_execution() {
    let project = TestProject::new();
    let source = project.path("visible_int.apl");
    let package = project.path("visible_int_package");
    fs::write(&source, include_str!("../../../examples/visible_int.apl")).unwrap();

    let portable = apl().arg("run").arg(&source).output().unwrap();
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "2");

    let compiled = apl()
        .arg("compile-auto")
        .arg(&source)
        .arg(&package)
        .env("CARGO_TARGET_DIR", project.path("cargo-cache"))
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let executable = package.join("target/debug").join(format!(
        "visible_int_compiled{}",
        std::env::consts::EXE_SUFFIX
    ));
    let output = Command::new(executable).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "2");
}

impl TestProject {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "apl_cli_portable_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(root.join("libraries")).unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

impl Drop for TestProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
#[cfg(all(target_arch = "x86_64", any(target_os = "windows", target_os = "linux")))]
fn thread_compile_uses_declared_relative_output_with_cargo_target_override() {
    let project = TestProject::new();
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/threads_copy.apl");
    let external_target = project.path("external_cargo_target");
    let compiled = apl()
        .arg("compile")
        .arg(&source)
        .arg("thread_package")
        .current_dir(&project.root)
        .env("CARGO_TARGET_DIR", &external_target)
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let executable = project.path("thread_package")
        .join("target/debug")
        .join(format!("threads_copy_compiled{}", std::env::consts::EXE_SUFFIX));
    assert!(executable.is_file(), "{}", executable.display());
    let output = Command::new(executable).output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "hellohello");
}

fn apl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_apl"))
}

#[test]
fn default_check_and_run_use_the_portable_apl_pipeline() {
    let project = TestProject::new();
    let main = project.path("main.apl");
    fs::write(
        &main,
        "func anys VTime answer() {\n  return 42\n}\nAVInt std::main() {\n  out answer()\n  return 0\n}",
    )
    .unwrap();

    let checked = apl().arg("check").arg(&main).output().unwrap();
    assert!(checked.status.success());
    assert_eq!(
        String::from_utf8(checked.stdout).unwrap(),
        "ok: portable linked program\n"
    );

    let run = apl().arg("run").arg(&main).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8(run.stdout).unwrap(), "42");

    let invalid_source = "out \"\u{451}\u{436}\"\nAVInt value 1";
    let reference_error = apl_parser::parse_program(invalid_source).unwrap_err();
    assert_eq!((reference_error.line, reference_error.column), (2, 13));
    fs::write(&main, invalid_source).unwrap();
    let invalid = apl().arg("check").arg(&main).output().unwrap();
    assert!(!invalid.status.success());
    assert_eq!(
        String::from_utf8(invalid.stderr).unwrap(),
        "compile error at 2:13\n\n>> AVInt value 1\n               ^\nexpected `=`\n"
    );

    fs::write(
        &main,
        "AVInt std::main() {\n  out \"ok\"\n  if true {\n    out missing\n  }\n  return 0\n}",
    )
    .unwrap();
    let semantic = apl().arg("check").arg(&main).output().unwrap();
    assert!(!semantic.status.success());
    assert_eq!(
        String::from_utf8(semantic.stderr).unwrap(),
        "compile error at 4:5\n\n>>     out missing\n       ^^^\nunknown variable `missing`\n"
    );
}

#[test]
fn fixed_missing_semantic_position_regression_reports_location() {
    let project = TestProject::new();
    let source = project.path("missing_semantic_position.apl");
    fs::write(
        &source,
        include_str!("../../../tests/regressions/fixed/p1_missing_semantic_position.apl"),
    )
    .unwrap();
    let output = apl().arg("check").arg(&source).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "compile error at 2:3\n\n>>   out missing\n     ^^^\nunknown variable `missing`\n"
    );
}

#[test]
fn fixed_class_secret_output_regression_is_rejected_before_run() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/regressions/fixed/p0_class_secret_out.apl");

    let checked = apl().arg("check").arg(&source).output().unwrap();
    assert!(!checked.status.success());
    assert!(
        String::from_utf8_lossy(&checked.stderr)
            .contains("secret expression denied `out`"),
        "stderr: {}",
        String::from_utf8_lossy(&checked.stderr)
    );
}

#[test]
fn check_flag_uses_the_portable_apl_pipeline() {
    let project = TestProject::new();
    let main = project.path("check_flag.apl");
    fs::write(
        &main,
        "AVInt std::main() {\n  out \"checked\"\n  return 0\n}",
    )
    .unwrap();

    let checked = apl().arg("--check").arg(&main).output().unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert_eq!(
        String::from_utf8(checked.stdout).unwrap(),
        "ok: portable linked program\n"
    );
}

#[test]
fn build_lib_defaults_to_a_source_adjacent_module_and_links_it() {
    let project = TestProject::new();
    let source = project.path("libraries").join("sample.apl");
    let artifact = source.with_extension("aplmod");
    let main = project.path("main.apl");
    fs::write(&source, "func anys VTime sample.answer() {\n  return 42\n}").unwrap();
    fs::write(
        &main,
        "include >> sample\nAVInt std::main() {\n  out sample::answer()\n  return 0\n}",
    )
    .unwrap();

    let built = apl().arg("build-lib").arg(&source).output().unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(artifact.is_file(), "{}", artifact.display());
    assert_eq!(
        String::from_utf8(built.stdout).unwrap(),
        format!("built library: {}\n", artifact.display())
    );

    let run = apl().arg("run").arg(&main).output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8(run.stdout).unwrap(), "42");

    let explicit = project.path("explicit.aplmod");
    let rebuilt = apl()
        .arg("build-lib")
        .arg(&source)
        .arg(&explicit)
        .output()
        .unwrap();
    assert!(
        rebuilt.status.success(),
        "{}",
        String::from_utf8_lossy(&rebuilt.stderr)
    );
    assert!(explicit.is_file(), "{}", explicit.display());
}

#[test]
fn portable_match_while_handlers_and_error_return_are_end_to_end() {
    let project = TestProject::new();
    let main = project.path("control.apl");
    fs::write(
        &main,
        r#"AVInt std::main() {
  AVInt count = 0
  match 4 {
    case 1, 2 {
      out "small"
    }
    case 3..5 {
      out "range"
    }
    case default {
      out "default"
    }
  }
  while (false) (2) {
    out "bad"
  } limit {
    out "bad"
  } else {
    out ":else"
  }
  while (true) (2) {
    count++
  } limit {
    out ":limit"
  }
  out ":"
  out count
  return 0
}
"#,
    )
    .unwrap();

    let run = apl().arg("run").arg(&main).output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8(run.stdout).unwrap(), "range:else:limit:2");

    for (cases, expected) in [
        (
            "case 2 {\n}\ncase 2 {\n}",
            "overlapping or unreachable match pattern",
        ),
        (
            "case 1..3 {\n}\ncase 3..5 {\n}",
            "overlapping or unreachable match pattern",
        ),
        (
            "case 3..1 {\n}",
            "invalid match range: start is greater than end",
        ),
    ] {
        fs::write(
            &main,
            format!("AVInt std::main() {{\n  match 2 {{\n{cases}\n  }}\n  return 0\n}}"),
        )
        .unwrap();
        let invalid = apl().arg("check").arg(&main).output().unwrap();
        assert!(!invalid.status.success(), "accepted `{cases}`");
        assert!(
            String::from_utf8_lossy(&invalid.stderr).contains(expected),
            "{}",
            String::from_utf8_lossy(&invalid.stderr)
        );
    }

    fs::write(
        &main,
        r#"func anys VTime abort() {
  return(ERR=["boom"][7])
}
AVInt std::main() {
  abort()
  return 0
}
"#,
    )
    .unwrap();
    let failed = apl().arg("run").arg(&main).output().unwrap();
    assert_eq!(failed.status.code(), Some(7));
    assert_eq!(String::from_utf8(failed.stderr).unwrap(), "boom\n");
}

#[test]
fn default_run_resolves_named_modules_for_the_apl_compiler() {
    let project = TestProject::new();
    let library_source = project.path("math.apl");
    let library_artifact = project.path("libraries").join("math.aplmod");
    let main = project.path("main.apl");
    fs::write(
        &library_source,
        "func anys VTime math.internal(anys VTime value) {\n  return value + 1\n}\nfunc anys VTime math.answer() {\n  return math.internal(41)\n}",
    )
    .unwrap();
    fs::write(
        &main,
        "include >> math\nexclude \"internal\" << math\nAVInt std::main() {\n  out math::answer()\n  return 0\n}",
    )
    .unwrap();

    let emitted = apl()
        .arg("emit-module")
        .arg(&library_source)
        .arg(&library_artifact)
        .output()
        .unwrap();
    assert!(
        emitted.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted.stderr)
    );

    let run = apl().arg("run").arg(&main).output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8(run.stdout).unwrap(), "42");

    let low_ir = project.path("main.apllow");
    let emitted_low = apl()
        .arg("emit-native-ir")
        .arg(&main)
        .arg(&low_ir)
        .output()
        .unwrap();
    assert!(
        emitted_low.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted_low.stderr)
    );
    assert!(fs::read_to_string(&low_ir)
        .unwrap()
        .starts_with(apl_compiler::NATIVE_IR_PROTOCOL));

    let inspected = apl()
        .arg("inspect-native-ir")
        .arg(&low_ir)
        .output()
        .unwrap();
    assert!(inspected.status.success());
    let description = String::from_utf8(inspected.stdout).unwrap();
    assert!(description.contains("low-ir APLLOW1"));
    assert!(description.contains("[CALL_SLOT, 1, 0]"));
    assert!(description.contains("manifest [APLMAN1, [[base, []], [math, [math.internal]]]]"));

    let native_abi = project.path("main.aplabi");
    let emitted_abi = apl()
        .arg("emit-native-abi")
        .arg(&main)
        .arg(apl_compiler::WINDOWS_X64_TARGET)
        .arg(&native_abi)
        .output()
        .unwrap();
    assert!(
        emitted_abi.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted_abi.stderr)
    );
    assert!(fs::read_to_string(&native_abi)
        .unwrap()
        .starts_with(apl_compiler::NATIVE_ABI_PROTOCOL));

    let inspected_abi = apl()
        .arg("inspect-native-abi")
        .arg(&native_abi)
        .output()
        .unwrap();
    assert!(inspected_abi.status.success());
    let abi_description = String::from_utf8(inspected_abi.stdout).unwrap();
    assert!(abi_description.contains("native-abi APLABI1"));
    assert!(abi_description.contains("target x86_64-pc-windows-msvc win64"));
    assert!(abi_description.contains("CALL_SLOT [8, 1, 0]"));
    assert!(abi_description.contains("manifest [APLMAN1, [[base, []], [math, [math.internal]]]]"));

    let assembly_path = project.path("main.s");
    let emitted_assembly = apl()
        .arg("emit-assembly")
        .arg(&main)
        .arg(apl_compiler::WINDOWS_X64_TARGET)
        .arg(&assembly_path)
        .output()
        .unwrap();
    assert!(
        emitted_assembly.status.success(),
        "{}",
        String::from_utf8_lossy(&emitted_assembly.stderr)
    );
    let assembly = fs::read_to_string(assembly_path).unwrap();
    assert!(assembly.starts_with(
        "# APLASM1 runtime-abi=2 target=x86_64-pc-windows-msvc\n.intel_syntax noprefix\n"
    ));
    assert!(assembly.contains("call apl_fn_1"));
    assert!(assembly.contains("call apl_rt_out"));
    assert!(assembly.contains(".section .rdata,\"dr\""));
    assert!(!assembly.contains("math.internal"));
}
