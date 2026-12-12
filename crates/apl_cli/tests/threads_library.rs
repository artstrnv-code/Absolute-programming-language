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
            "apl_threads_library_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(root.join("libraries")).unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn build_threads_module(&self) {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libraries/threads.apl");
        fs::copy(&source, self.path("libraries/threads.apl")).unwrap();
        let output = apl()
            .current_dir(&self.root)
            .arg("build-lib")
            .arg(source)
            .arg(self.path("libraries/threads.aplmod"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn write_program(&self) -> PathBuf {
        let path = self.path("program.apl");
        fs::write(
            &path,
            r#"include >> threads

station depot {
  links inbox
}

station inbox {
  write AVInt payload = 7
}

thread worker {
  AVInt count = 1
  start "depot"
  go inbox when payload == 7
  count += payload
  out "thread module ok\n"
}
"#,
        )
        .unwrap();
        path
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
fn threads_contract_module_is_explicit_and_portable() {
    let project = TestProject::new();
    project.build_threads_module();
    let program = project.write_program();

    let check = apl()
        .current_dir(&project.root)
        .arg("--check")
        .arg(&program)
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&check.stdout), "ok: threaded program\n");

    let run = apl()
        .current_dir(&project.root)
        .arg("run")
        .arg(&program)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "thread module ok\n");

    let package = project.path("compiled");
    let compile = apl()
        .current_dir(&project.root)
        .arg("compile-auto")
        .arg(&program)
        .arg(&package)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr)
    );
    let executable = package
        .join("target")
        .join("debug")
        .join(format!("program_compiled{}", std::env::consts::EXE_SUFFIX));
    assert!(executable.is_file(), "missing {}", executable.display());
    let compiled_run = Command::new(&executable).current_dir(&project.root).output().unwrap();
    assert!(
        compiled_run.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&compiled_run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&compiled_run.stdout), "thread module ok\n");
}
