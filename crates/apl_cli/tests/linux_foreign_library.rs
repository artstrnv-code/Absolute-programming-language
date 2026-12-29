#![cfg(target_os = "linux")]

use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "apl_linux_foreign_library_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn source(&self) -> PathBuf {
        self.0.join("libc.apl")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn apl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_apl"))
}

const SOURCE: &str = r#"include >> "libc.so.6"

DLLfunc Int libc::getpid()

AVInt std::main() {
  VTime pid = libc::getpid()
  out (pid > 0)
  return 0
}
"#;

#[test]
fn linux_shared_library_import_runs_portable_and_native() {
    let project = Project::new();
    let source = project.source();
    fs::write(&source, SOURCE).unwrap();

    let portable = apl().arg("run").arg(&source).output().unwrap();
    assert!(
        portable.status.success(),
        "{}",
        String::from_utf8_lossy(&portable.stderr)
    );
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true");

    let package = project.0.join("native_package");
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
    let executable = package
        .join("target")
        .join("debug")
        .join("libc_compiled_native");
    let native = Command::new(executable).output().unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true");
}
