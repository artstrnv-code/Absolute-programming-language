use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, UdpSocket},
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
            "apl_net_library_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(root.join("libraries")).unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn build_module(&self) {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libraries/net.apl");
        let output = apl()
            .arg("emit-module")
            .arg(source)
            .arg(self.path("libraries/net.aplmod"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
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

fn run_with_server(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn serve_once(listener: TcpListener) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = [0_u8; 4];
        stream.read_exact(&mut request).unwrap();
        assert_eq!(&request, b"ping");
        stream.write_all(b"pong").unwrap();
    })
}

fn serve_udp_once(socket: UdpSocket) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        socket.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        let mut request = [0_u8; 4];
        let (size, peer) = socket.recv_from(&mut request).unwrap();
        assert_eq!(&request[..size], b"ping");
        socket.send_to(b"pong", peer).unwrap();
    })
}

#[test]
fn net_tcp_contract_runs_through_portable_and_native_cli_paths() {
    let project = TestProject::new();
    project.build_module();

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let source = project.path("net_program.apl");
    fs::write(
        &source,
        format!(
            "include >> net\n\nAVInt std::main() {{\n  VTime socket = net::connect(\"127.0.0.1\", {port})\n  net::send(socket, std::bytes(\"ping\"))\n  VTime response = net::receive(socket, 4)\n  out std::str(response)\n  out \":\"\n  out net::close(socket)\n  return 0\n}}\n"
        ),
    )
    .unwrap();

    let server = serve_once(listener);
    let portable = run_with_server(&mut apl().arg("run").arg(&source));
    server.join().unwrap();
    assert_eq!(portable, "[112, 111, 110, 103]:true");

    if std::env::consts::ARCH != "x86_64" || (!cfg!(windows) && !cfg!(target_os = "linux")) {
        return;
    }

    let package = project.path("native_package");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    // Compile after choosing the native server port: the port is embedded in
    // the generated image and changing the source afterwards would not change
    // the executable being tested.
    fs::write(
        &source,
        format!(
            "include >> net\n\nAVInt std::main() {{\n  VTime socket = net::connect(\"127.0.0.1\", {port})\n  net::send(socket, std::bytes(\"ping\"))\n  VTime response = net::receive(socket, 4)\n  out std::str(response)\n  out \":\"\n  out net::close(socket)\n  return 0\n}}\n"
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
    let executable = package.join("target").join("debug").join(format!(
        "net_program_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));

    let server = serve_once(listener);
    let native = Command::new(&executable).output().unwrap();
    server.join().unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(
        String::from_utf8(native.stdout).unwrap(),
        "[112, 111, 110, 103]:true"
    );
}

#[test]
fn net_udp_contract_runs_through_portable_and_native_cli_paths() {
    let project = TestProject::new();
    project.build_module();

    let server = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    let port = server.local_addr().unwrap().port();
    let source = project.path("udp_program.apl");
    let program = format!(
        "include >> net\n\nAVInt std::main() {{\n  VTime socket = net::udp_bind(\"127.0.0.1\", 0)\n  net::udp_send_to(socket, \"127.0.0.1\", {port}, std::bytes(\"ping\"))\n  VTime response = net::udp_receive_from(socket, 4)\n  out std::str(std::get(response, 0))\n  out std::str(\":\")\n  out net::close(socket)\n  return 0\n}}\n"
    );
    let program = program.replace(
        "  VTime socket = net::udp_bind(\"127.0.0.1\", 0)\n",
        "  VTime socket = net::udp_bind(\"127.0.0.1\", 0)\n  net::set_timeout(socket, 5000)\n",
    );
    fs::write(&source, program).unwrap();

    let server_thread = serve_udp_once(server);
    let portable = run_with_server(&mut apl().arg("run").arg(&source));
    server_thread.join().unwrap();
    assert_eq!(portable, "[112, 111, 110, 103]:true");

    if std::env::consts::ARCH != "x86_64" || (!cfg!(windows) && !cfg!(target_os = "linux")) {
        return;
    }

    let package = project.path("udp_native_package");
    let server = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    let port = server.local_addr().unwrap().port();
    fs::write(
        &source,
        format!(
            "include >> net\n\nAVInt std::main() {{\n  VTime socket = net::udp_bind(\"127.0.0.1\", 0)\n  net::udp_send_to(socket, \"127.0.0.1\", {port}, std::bytes(\"ping\"))\n  VTime response = net::udp_receive_from(socket, 4)\n  out std::str(std::get(response, 0))\n  out std::str(\":\")\n  out net::close(socket)\n  return 0\n}}\n"
        ),
    )
    .unwrap();
    let source_text = fs::read_to_string(&source).unwrap();
    fs::write(
        &source,
        source_text.replace(
            "  VTime socket = net::udp_bind(\"127.0.0.1\", 0)\n",
            "  VTime socket = net::udp_bind(\"127.0.0.1\", 0)\n  net::set_timeout(socket, 5000)\n",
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
    let executable = package.join("target").join("debug").join(format!(
        "udp_program_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));
    let server_thread = serve_udp_once(server);
    let native = Command::new(&executable).output().unwrap();
    server_thread.join().unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(
        String::from_utf8(native.stdout).unwrap(),
        "[112, 111, 110, 103]:true"
    );
}
