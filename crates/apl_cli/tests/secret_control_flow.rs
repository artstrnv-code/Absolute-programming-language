use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("apl_secret_flow_{}_{}", std::process::id(), unique));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, source).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn apl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_apl"))
}

const DYNAMIC_LEAK: &str = r#"func anys VTime leak(anys VTime value) {
  if value == 10 {
    out "yes"
  }
  return NONE
}
AVInt std::main() {
  SASVInt m = 10
  leak(m)
  return 0
}
"#;

#[test]
fn secret_control_values_are_rejected_before_execution() {
    let scratch = Scratch::new();
    for (name, body) in [
        ("if", "if m == 10 {\n    out \"yes\"\n  }"),
        (
            "while_condition",
            "while (m == 10) (1) {\n    out \"yes\"\n  }",
        ),
        ("while_limit", "while (true) (m) {\n    out \"yes\"\n  }"),
        (
            "match",
            "match m {\n    case 10 {\n      out \"yes\"\n    }\n  }",
        ),
        ("pick", "pick([1:SASV]): item {\n    out \"yes\"\n  }"),
    ] {
        let source = format!("AVInt std::main() {{\n  SASVInt m = 10\n  {body}\n  return 0\n}}\n");
        let path = scratch.write(&format!("{name}.apl"), &source);
        let output = apl().arg("--check").arg(path).output().unwrap();
        assert!(!output.status.success(), "{name}: unexpectedly compiled");
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(
            diagnostic.contains("secret expression denied"),
            "{name}: {diagnostic}"
        );
    }
}

#[test]
fn dynamic_anys_cannot_turn_a_secret_into_public_output() {
    let scratch = Scratch::new();
    let source = scratch.write("dynamic_leak.apl", DYNAMIC_LEAK);
    let checked = apl().arg("--check").arg(&source).output().unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );

    let portable = apl().arg("run").arg(&source).output().unwrap();
    assert!(!portable.status.success());
    assert!(portable.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&portable.stderr).contains("secret-dependent control flow denied")
    );
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "windows", target_os = "linux")
))]
fn native_dynamic_anys_cannot_turn_a_secret_into_public_output() {
    let scratch = Scratch::new();
    let source = scratch.write("dynamic_leak.apl", DYNAMIC_LEAK);
    let package = scratch.0.join("native");
    let compiled = apl()
        .arg("compile-native")
        .arg(&source)
        .arg(&package)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let executable = package.join("target").join("debug").join(format!(
        "dynamic_leak_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));
    let output = Command::new(executable).output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("secret-dependent control flow denied")
    );
}
