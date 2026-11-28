use std::{fs, path::PathBuf, process::{Command, Output}, time::{SystemTime, UNIX_EPOCH}};

struct Project(PathBuf);
impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn apl() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_apl"));
    cmd.env_remove("CARGO_TARGET_DIR");
    cmd.env("APL_NATIVE_RUNTIME_DIR", PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../apl_native_runtime"));
    cmd
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

const SOURCE: &str = r#"using namespace std
AVInt calls = 0
func anys VTime index_once() {
  calls += 1
  return 1
}
AVInt main() {
  AVInt mode = input
  List matrix [
    # Separate rows, blank lines, and mixed separators.
    [1, 2]

    [3, 4],
    [5, (2 +
      4)]
  ]
  List values = [10, NONE, 30]
  if mode == 1 {
    set(values, -1, 0)
  }
  if mode == 2 {
    out del(values, ^0)
  }
  if mode == 3 {
    out values[::0]
  }
  if mode == 4 {
    VTime bad = "1"
    set(values, bad, 0)
  }
  out matrix
  out ":"
  out 81 ** (1.0 / 2.0)
  out ":"
  out pow(16.0, -0.5)
  out ":"
  out (-4.0) ** 0.5
  out ":"
  out values[-1]
  out ":"
  out values[^index_once()]
  out ":"
  out calls
  out ":"
  out get(values, 1, 99)
  out ":"
  out get(values, -1, 99)
  out ":"
  out get(values, ^2, 99)
  out ":"
  out values[^2:^0]
  out ":"
  out values[::-1]
  out ":"
  out values[^0]
  out ":"
  out values[^(0 - 1)]
  out ":"
  out values[-1:]
  out ":"
  out values[^99]
  out ":"
  out "abc"[^1]
  out ":"
  out bytes("AB")[^1]
  out ":"
  out values[1::9223372036854775807]
  out ":"
  set(values, ^1, 40)
  out del(values, 0)
  out ":"
  out values
  out ":"
  VTime alias = values
  out del(alias, ^1)
  out ":"
  out alias
  out ":"
  out values
  return 0
}
"#;

#[test]
fn list_indices_match_portable_and_native_execution() {
    let project = Project(std::env::temp_dir().join(format!("apl_lists_{}_{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos())));
    fs::create_dir_all(&project.0).unwrap();
    let source = project.0.join("lists.apl");
    fs::write(&source, SOURCE).unwrap();
    let expected = "[[1, 2], [3, 4], [5, 6]]:9:0.25:NONE:NONE:30:1:NONE:99:NONE:[NONE, 30]:[30, NONE, 10]:NONE:NONE:NONE:NONE:c:66:[NONE]:10:[NONE, 40]:40:[NONE]:[NONE, 40]";
    let portable = success(apl().arg("run").arg(&source).args(["--", "-1", "0"]).output().unwrap());
    assert_eq!(portable, expected);
    for mode in ["1", "2", "3", "4"] {
        let output = apl().arg("run").arg(&source).args(["--", "-1", mode]).output().unwrap();
        assert!(!output.status.success(), "mode {mode} should fail");
    }
    // A secret fallback must remain protected even when the selected item is public.
    let secret = project.0.join("secret.apl");
    fs::write(&secret, "AVInt std::main() {\n  List x = [1]\n  SASVInt hidden = 2\n  out std::get(x, 0, hidden)\n  return 0\n}").unwrap();
    let output = apl().arg("--check").arg(&secret).output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("secret"));

    if !cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux"))) { return; }
    let package = project.0.join("native");
    success(apl().arg("compile-native").arg(&source).arg(&package).output().unwrap());
    let executable = package.join("target/debug").join(if cfg!(windows) { "lists_compiled_native.exe" } else { "lists_compiled_native" });
    assert_eq!(success(Command::new(&executable).args(["-1", "0"]).output().unwrap()), expected);
    for mode in ["1", "2", "3", "4"] {
        let output = Command::new(&executable).args(["-1", mode]).output().unwrap();
        assert!(!output.status.success(), "native mode {mode} should fail");
        assert!(!output.stderr.is_empty());
    }
}

#[test]
#[cfg(all(target_arch = "x86_64", any(target_os = "windows", target_os = "linux")))]
fn recursive_function_lists_are_frame_local_in_native_execution() {
    let project = Project(std::env::temp_dir().join(format!(
        "apl_recursive_lists_{}_{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    fs::create_dir_all(&project.0).unwrap();
    let source = project.0.join("recursive_lists.apl");
    let package = project.0.join("native");
    fs::write(
        &source,
        r#"AVBool decimal_started = false
func AVStr fraction(AVInt value, AVInt divisor) {
  AVInt digit = 0
  while (value >= divisor) (-1) {
    digit += 1
    value -= divisor
  }
  if value == 0 {
    return std::str(digit)
  }
  List digits = [std::str(digit)]
  if decimal_started == false {
    std::add(digits, ".")
    decimal_started = true
  }
  std::add(digits, fraction(value * 10, divisor))
  return std::join(digits, "")
}
AVInt std::main() {
  out fraction(1, 2 ** 8)
  return 0
}"#,
    )
    .unwrap();

    assert_eq!(success(apl().arg("run").arg(&source).output().unwrap()), "0.00390625");
    success(
        apl()
            .arg("compile-native")
            .arg(&source)
            .arg(&package)
            .output()
            .unwrap(),
    );
    let executable = package.join("target/debug").join(if cfg!(windows) {
        "recursive_lists_compiled_native.exe"
    } else {
        "recursive_lists_compiled_native"
    });
    assert_eq!(
        success(Command::new(&executable).output().unwrap()),
        "0.00390625"
    );
}
