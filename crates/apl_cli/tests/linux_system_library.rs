#![cfg(target_os = "linux")]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct TestProject {
    root: PathBuf,
}

impl TestProject {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "apl_linux_system_library_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(root.join("libraries")).unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn build_modules(&self, names: &[&str]) {
        for name in names {
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../libraries")
                .join(format!("{name}.apl"));
            fs::copy(&source, self.path(&format!("{name}.apl"))).unwrap();
            let output = apl()
                .current_dir(&self.root)
                .arg("emit-module")
                .arg(self.path(&format!("{name}.apl")))
                .arg(self.path(&format!("libraries/{name}.aplmod")))
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "failed to build {name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

impl Drop for TestProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn apl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_apl"))
}

#[test]
fn linux_fs_library_runs_through_portable_and_native_cli_paths() {
    let project = TestProject::new();
    project.build_modules(&["fs", "sys"]);

    let root = project.path("system-smoke");
    let renamed = root.join("renamed.txt");
    let source = project.path("linux_system.apl");
    fs::write(
        &source,
        format!(
            "include >> fs\ninclude >> sys\n\nAVInt std::main() {{\n  VTime dir = \"{}\"\n  VTime file = \"{}\"\n  VTime moved = \"{}\"\n  fs::mkdir(dir)\n  fs::write(file, \"APL\")\n  VTime exists = fs::exists(file)\n  VTime entries = fs::list(dir)\n  VTime size = fs::size(file)\n  VTime is_dir = fs::is_dir(dir)\n  fs::rename(file, moved)\n  VTime moved_exists = fs::exists(moved)\n  VTime canonical = fs::canonicalize(moved)\n  fs::remove_all(dir)\n  VTime removed = fs::exists(dir)\n  VTime pid = sys::pid()\n  VTime hostname = sys::hostname()\n  VTime executable = sys::executable()\n  VTime temporary = sys::temp_dir()\n  out exists\n  out \":\"\n  out std::len(entries)\n  out \":\"\n  out size\n  out \":\"\n  out is_dir\n  out \":\"\n  out moved_exists\n  out \":\"\n  out canonical != NONE\n  out \":\"\n  out removed\n  out \":\"\n  out pid > 0\n  out \":\"\n  out hostname != \"\"\n  out \":\"\n  out executable != \"\"\n  out \":\"\n  out temporary != \"\"\n  return 0\n}}\n",
            root.display(),
            root.join("file.txt").display(),
            renamed.display()
        ),
    )
    .unwrap();

    let portable = apl().arg("run").arg(&source).output().unwrap();
    assert!(
        portable.status.success(),
        "{}",
        String::from_utf8_lossy(&portable.stderr)
    );
    assert_eq!(
        String::from_utf8(portable.stdout).unwrap(),
        "true:1:3:true:true:true:false:true:true:true:true"
    );

    let package = project.path("native_package");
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
        .join("linux_system_compiled_native");
    let native = Command::new(&executable).output().unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(
        String::from_utf8(native.stdout).unwrap(),
        "true:1:3:true:true:true:false:true:true:true:true"
    );
}
