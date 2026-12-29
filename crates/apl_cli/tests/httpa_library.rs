#![cfg(target_os = "linux")]

use std::{
    fs,
    io::{Read, Write},
    net::{Shutdown, TcpListener},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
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
            "apl_httpa_library_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(root.join("libraries")).unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn build_modules(&self) {
        for name in ["net", "httpA"] {
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../libraries")
                .join(format!("{name}.apl"));
            fs::copy(&source, self.path(&format!("{name}.apl"))).unwrap();
            let metadata = source.with_extension("metadata.toml");
            fs::copy(
                &metadata,
                self.path(&format!("libraries/{name}.metadata.toml")),
            )
            .unwrap();
            let output = apl()
                .current_dir(&self.root)
                .arg("build-lib")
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

fn serve_http(listener: TcpListener) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        let mut byte = [0_u8; 1];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        let request = String::from_utf8(request).unwrap();
        assert!(request.starts_with("GET /health HTTP/1.1\r\n"));
        assert!(request.contains("Host: 127.0.0.1\r\n"));
        stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nhello world",
        )
        .unwrap();
        stream.shutdown(Shutdown::Both).unwrap();
    })
}

#[test]
fn httpa_get_reads_local_response_portable_and_native() {
    let project = TestProject::new();
    project.build_modules();

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let source = project.path("httpa_program.apl");
    fs::write(
        &source,
        format!(
            "include >> httpA\n\nAVInt std::main() {{\n  VTime response = httpA::get(\"127.0.0.1\", {port}, \"/health\")\n  out std::get(response, 0)\n  out \":\"\n  out std::get(response, 2)\n  return 0\n}}\n"
        ),
    )
    .unwrap();

    let server = serve_http(listener);
    let portable = apl().arg("run").arg(&source).output().unwrap();
    server.join().unwrap();
    assert!(
        portable.status.success(),
        "{}",
        String::from_utf8_lossy(&portable.stderr)
    );
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "200:hello world");

    let package = project.path("native_package");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    fs::write(
        &source,
        format!(
            "include >> httpA\n\nAVInt std::main() {{\n  VTime response = httpA::get(\"127.0.0.1\", {port}, \"/health\")\n  out std::get(response, 0)\n  out \":\"\n  out std::get(response, 2)\n  return 0\n}}\n"
        ),
    )
    .unwrap();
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
        .join("httpa_program_compiled_native");
    let server = serve_http(listener);
    let native = Command::new(&executable).output().unwrap();
    server.join().unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "200:hello world");
}
