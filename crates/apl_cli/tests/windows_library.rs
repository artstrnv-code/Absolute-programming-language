#![cfg(windows)]

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

static MODULE_CACHE: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();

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
            "apl_windows_library_{}_{}",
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
        // Keep this test project self-contained.  Resolve the complete
        // metadata dependency closure instead of relying on whatever happened
        // to be generated beside the Cargo target.
        self.build_modules(&["winABS"]);
    }

    fn build_modules(&self, names: &[&str]) {
        let library_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libraries");
        let resolved = resolve_module_names(&library_root, names);
        let mut cache_key = names.iter().copied().collect::<Vec<_>>();
        cache_key.sort_unstable();
        let cache_key = cache_key.join(",");
        let cache_root = cached_modules(&library_root, &resolved, &cache_key);
        for name in resolved {
            let local_source = self.path(&format!("{name}.apl"));
            fs::copy(library_root.join(format!("{name}.apl")), &local_source).unwrap();
            let metadata = library_root.join(format!("{name}.metadata.toml"));
            if metadata.exists() {
                fs::copy(&metadata, self.path(&format!("{name}.metadata.toml"))).unwrap();
                fs::copy(
                    &metadata,
                    self.path(&format!("libraries/{name}.metadata.toml")),
                )
                .unwrap();
            }
            fs::copy(
                cache_root.join(format!("libraries/{name}.aplmod")),
                self.path(&format!("libraries/{name}.aplmod")),
            )
            .unwrap();
        }
    }

    fn write_program(&self, name: &str, source: &str) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, source).unwrap();
        path
    }
}

fn resolve_module_names(library_root: &Path, names: &[&str]) -> Vec<String> {
    let mut pending = names
        .iter()
        .map(|name| (*name).to_string())
        .collect::<Vec<_>>();
    let mut resolved = Vec::new();
    while let Some(name) = pending.pop() {
        if resolved.iter().any(|resolved_name| resolved_name == &name) {
            continue;
        }
        let metadata = library_root.join(format!("{name}.metadata.toml"));
        if metadata.exists() {
            for dependency in metadata_dependencies(&fs::read_to_string(&metadata).unwrap()) {
                if !resolved
                    .iter()
                    .any(|resolved_name| resolved_name == &dependency)
                    && !pending
                        .iter()
                        .any(|pending_name| pending_name == &dependency)
                {
                    pending.push(dependency);
                }
            }
        }
        resolved.push(name);
    }
    // Build dependencies before their consumers. The ordering is stable and
    // keeps test diagnostics reproducible.
    resolved.reverse();
    resolved
}

fn cached_modules(library_root: &Path, names: &[String], key: &str) -> PathBuf {
    let cache = MODULE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache.lock().unwrap();
    if let Some(root) = cache.get(key) {
        return root.clone();
    }

    let root = std::env::temp_dir().join(format!(
        "apl_windows_library_cache_{}_{}",
        std::process::id(),
        cache.len()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("libraries")).unwrap();
    for name in names {
        let source = root.join(format!("{name}.apl"));
        fs::copy(library_root.join(format!("{name}.apl")), &source).unwrap();
        let metadata = library_root.join(format!("{name}.metadata.toml"));
        if metadata.exists() {
            fs::copy(&metadata, root.join(format!("{name}.metadata.toml"))).unwrap();
            fs::copy(&metadata, root.join(format!("libraries/{name}.metadata.toml"))).unwrap();
        }
        let output = apl()
            .current_dir(&root)
            .arg("emit-module")
            .arg(source)
            .arg(root.join(format!("libraries/{name}.aplmod")))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "failed to build {name}: status={} stdout={} stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    cache.insert(key.to_owned(), root.clone());
    root
}

fn metadata_dependencies(metadata: &str) -> Vec<String> {
    let Some(line) = metadata
        .lines()
        .find(|line| line.trim_start().starts_with("dependencies"))
    else {
        return Vec::new();
    };
    let Some((_, values)) = line.split_once('=') else {
        return Vec::new();
    };
    values
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|value| value.trim().trim_matches('"').to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

#[test]
fn metadata_dependencies_support_quoted_and_bare_values() {
    assert_eq!(
        metadata_dependencies(r#"dependencies = ["windows", "gfx"]"#),
        vec!["windows", "gfx"]
    );
    assert_eq!(
        metadata_dependencies("dependencies = [classes]"),
        vec!["classes"]
    );
}

#[test]
fn winabs_dependency_closure_is_dependency_first() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libraries");
    assert_eq!(
        resolve_module_names(&root, &["winABS"]),
        vec!["windows", "raw_memory", "classes", "bitops", "gfx", "winABS"]
    );
}

impl Drop for TestProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn apl() -> Command {
    let cli = std::env::var_os("APL_WINDOWS_TEST_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_apl")));
    let mut command = Command::new(cli);
    command.env_remove("CARGO_TARGET_DIR");
    command.env(
        "APL_NATIVE_RUNTIME_DIR",
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../apl_native_runtime"),
    );
    command
}

// A broken message pump must fail the test instead of waiting forever for UI.
fn run_bounded(command: &mut Command) -> Output {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped())
        .stderr(Stdio::piped()).spawn().unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(90) {
            child.kill().unwrap();
            let output = child.wait_with_output().unwrap();
            panic!("message loop timed out: {}", String::from_utf8_lossy(&output.stderr));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

fn minimal_icon() -> Vec<u8> {
    let mut bytes = vec![
        0, 0, 1, 0, 1, 0, 1, 1, 0, 0, 1, 0, 32, 0, 48, 0, 0, 0, 22, 0, 0, 0,
    ];
    bytes.extend_from_slice(&40_u32.to_le_bytes());
    bytes.extend_from_slice(&1_i32.to_le_bytes());
    bytes.extend_from_slice(&2_i32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&32_u16.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&4_u32.to_le_bytes());
    bytes.extend_from_slice(&0_i32.to_le_bytes());
    bytes.extend_from_slice(&0_i32.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&[0x00, 0x80, 0xff, 0xff, 0, 0, 0, 0]);
    bytes
}

// Historical monolithic-host suite retained temporarily as migration context.
// The active test below covers the explicit `windows`/`winABS` DLL contract.
#[allow(dead_code)]
const WINDOWS_PROGRAM: &str = r#"include >> classes
include >> windows

class TestWindowApplication {
  class::inheritance "WindowApplication"
  AVBool destroy_handled = false
  AVBool paint_handled = false

  func anys VTime __init__(anys VTime window) {
    self.window = window
    windows.set_deferred_close(window, true)
  }

  override func anys VTime on_destroy(anys VTime raw) {
    self.destroy_handled = true
    return true
  }

  override func anys VTime on_paint(anys VTime raw) {
    WindowEvent event = WindowEvent(raw)
    self.paint_handled = event.is_paint()
    return true
  }
}

AVInt std::main() {
  FileDialogConfig dialog = FileDialogConfig()
  dialog.title = "Open APL source"
  if false {
    VTime unused_open = dialog.open(0)
    VTime unused_save = dialog.save(0)
    Icon unused_icon = Icon("unused.ico", 16, 16)
    unused_icon.apply(0)
    unused_icon.destroy()
    out unused_open
    out unused_save
  }
  out windows::available()
  out ":"
  out std::len(windows::utf16("A"))
  if windows::available() {
    VTime library = windows::load_library("kernel32.dll")
    VTime procedure = windows::get_procedure(library, "GetCurrentProcessId", [], "U32")
    out ":"
    out windows::call(procedure, []) > 0
    out ":"
    out windows::close_library(library)
    VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC, 73)
    out ":"
    out windows::call(callback, [0, 12, 34, -5]) == 73
    VTime callback_event = windows::next_callback(callback)
    out ":"
    out (std::len(callback_event) == 4) and (std::get(callback_event, 1) == 12)
    out ":"
    out windows::next_callback(callback) == NONE
    out ":"
    out windows::destroy_callback(callback)
    ProcessResult child = ProcessResult(windows::run_process("cmd.exe", ["/D", "/V:ON", "/S", "/C", "set /p value=& <nul set /p =OUT:!value!& echo ERR>&2& exit /b 7"], "hello\n", ""))
    out ":"
    out child.exit_code == 7
    out ":"
    out child.stdout == "OUT:hello"
    out ":"
    out std::contains(child.stderr, "ERR")
    VTime async_child = windows::start_process("cmd.exe", ["/D", "/S", "/C", "echo READY& ping -n 2 127.0.0.1 >nul & echo DONE"], "", "")
    ProcessSnapshot live_child = ProcessSnapshot(windows::poll_process(async_child))
    out ":"
    out live_child.running
    ProcessResult async_result = ProcessResult(windows::wait_process(async_child))
    out ":"
    out async_result.exit_code == 0
    out ":"
    out std::contains(async_result.stdout, "READY")
    out ":"
    out std::contains(async_result.stdout, "DONE")
    VTime terminated_child = windows::start_process("cmd.exe", ["/D", "/S", "/C", "ping -n 30 127.0.0.1 >nul"], "", "")
    ProcessResult terminated_result = ProcessResult(windows::terminate_process(terminated_child))
    out ":"
    out terminated_result.exit_code != 0
    Accelerators shortcuts = Accelerators([[78, 203, 0]])
    WindowConfig config = WindowConfig()
    config.title = "APL test"
    config.width = 320
    config.height = 200
    config.minimum_width = 240
    config.minimum_height = 160
    config.accelerators = shortcuts.identity
    VTime window = config.create()
    out ":"
    out window > 0
    VTime client = windows::client_size(window)
    out ":"
    out (std::get(client, 0) > 0) and (std::get(client, 1) > 0)
    out ":"
    out windows::set_minimum_size(window, 320, 200)
    while (windows.next_event() != NONE) (-1) {
    }
    out ":"
    out windows::enable_window(window, false)
    out ":"
    out windows::enable_window(window, true)
    out ":"
    out windows::invalidate_window(window, false)
    out ":"
    out windows::set_timer(window, 601, 10)
    WindowEvent timer_event = WindowEvent(windows::wait_event())
    out ":"
    out timer_event.is_timer(601)
    out ":"
    out windows::kill_timer(window, 601)
    Menu menu_bar = Menu(false)
    Menu file_menu = Menu(true)
    file_menu.item(201, "Open")
    file_menu.separator()
    file_menu.item(202, "Exit")
    menu_bar.submenu(file_menu.identity, "File")
    menu_bar.attach(window)
    file_menu.enable(201, false)
    file_menu.enable(201, true)
    file_menu.check(201, true)
    file_menu.check(201, false)
    ControlConfig control = ControlConfig()
    control.class_name = windows::CLASS_RICHEDIT
    control.text = "one\r\ntwo"
    control.id = 101
    control.style += windows::ES_MULTILINE
    control.style += windows::ES_AUTOVSCROLL
    control.style += windows::WS_VSCROLL
    VTime label = control.create(window)
    out ":"
    out label > 0
    out ":"
    out windows::line_count(label) == 2
    out ":"
    out windows::set_selection(label, 0, 3)
    VTime selected = windows::selection(label)
    out ":"
    out (std::get(selected, 0) == 0) and (std::get(selected, 1) == 3)
    out ":"
    out windows::replace_selection(label, "three", true)
    out ":"
    out windows::window_text(label) == "three\r\ntwo"
    out ":"
    out windows::set_text_color(label, 0, 5, windows::rgb(255, 128, 0))
    out ":"
    out windows::set_background_color(label, 0, 5, windows::rgb(255, 255, 224))
    out ":"
    out windows::set_text_bold(label, 0, 5, true)
    VTime caret = windows::selection(label)
    out ":"
    out (std::get(caret, 0) == 5) and (std::get(caret, 1) == 5)
    out ":"
    out windows::set_text_font(label, 0, -1, "Consolas", 11)
    out ":"
    out windows::can_undo(label)
    out ":"
    out windows::undo(label)
    out ":"
    out windows::window_text(label) == "one\r\ntwo"
    out ":"
    out windows::can_redo(label)
    out ":"
    out windows::redo(label)
    out ":"
    out windows::window_text(label) == "three\r\ntwo"
    out ":"
    out windows::clear_history(label)
    out ":"
    out windows::can_undo(label) == false
    out ":"
    out windows::can_redo(label) == false
    out ":"
    out windows::enable_event(label, windows::ENM_SELCHANGE)
    out ":"
    out windows::_has_flag(windows::event_mask(label), windows::ENM_SELCHANGE)
    out ":"
    out windows::disable_event(label, windows::ENM_SELCHANGE)
    out ":"
    out windows::_has_flag(windows::event_mask(label), windows::ENM_SELCHANGE) == false
    out ":"
    out windows::first_visible_line(label) == 0
    out ":"
    out windows::scroll_lines(label, 1)
    out ":"
    out windows::focus(label)
    VTime found = windows::find_text(label, "THREE", 0, -1, false, true)
    out ":"
    out (std::get(found, 0) == 0) and (std::get(found, 1) == 5)
    out ":"
    out windows::find_text(label, "THREE", 0, -1, true, true) == NONE
    out ":"
    out windows::move_window(label, 8, 8, 160, 28, true)
    menu_bar.destroy()
    shortcuts.destroy()
    TestWindowApplication concrete_application = TestWindowApplication(window)
    WindowApplication application = concrete_application
    out ":"
    out windows::destroy_window(window)
    application.run()
    out ":"
    out application.main_destroyed
    out ":"
    out concrete_application.destroy_handled
    out ":"
    out windows::run_message_loop() == 0
    VTime second_window = windows::create_window("APL pump test", 320, 200)
    VTime third_window = windows::create_window("APL second pump test", 320, 200)
    windows::destroy_window(second_window)
    out ":"
    out windows::pump_messages() == true
    windows::destroy_window(third_window)
    out ":"
    out windows::pump_messages() == false
  }
  return 0
}
"#;

const EXPLICIT_WINDOWS_PROGRAM: &str = r#"include >> winABS

AVInt std::main() {
  out winABS::current_process_id() > 0
  out ":"
  out user32::IsWindow(0) == false
  out ":"
  out winABS::rgb(50, 170, 255)
  out ":"
  out winABS::paint_backbuffer_color(0, 16, 16, 0) == false
  out ":"
  out winABS::paint_backbuffer_cross(0, 16, 16, 0, 1) == false
  out ":"
  out winABS::paint_backbuffer_rectangles(0, 16, 16, 0, []) == false
  out ":"
  out winABS::wait_until_closed(0) == -1
  return 0
}
"#;

const WINDOWS_HANDLE_ROUNDTRIP_PROGRAM: &str = r#"include >> windows

AVInt std::main() {
  VTime device = user32::GetDC(0)
  if device == 0 {
    return(ERR=["GetDC failed"][1])
  }
  AVInt released = user32::ReleaseDC(0, device)
  if released == 0 {
    return(ERR=["ReleaseDC failed"][2])
  }
  out windows::retire(device)
  return 0
}
"#;

const FORGED_WINDOWS_POINTER_PROGRAM: &str = r#"include >> windows

AVInt std::main() {
  out user32::IsWindow(1234)
  return 0
}
"#;

const WINDOWS_MESSAGE_LOOP_PROGRAM: &str = r#"include >> winABS

AVInt std::main() {
  AVInt probe_stale = input
  VTime window = winABS::create_surface("APL message-loop test", 160, 120)
  if window == 0 {
    return(ERR=["create failed"][1])
  }
  # WM_NULL exercises a message for which TranslateMessage returns false.
  if user32::PostMessageW(window, 0, 0, 0) != true {
    return(ERR=["post null failed"][2])
  }
  if user32::PostMessageW(window, windows::WM_CLOSE, 0, 0) != true {
    return(ERR=["post close failed"][3])
  }
  out winABS::wait_until_closed(window)
  if probe_stale == 1 {
    out user32::IsWindow(window)
    return 1
  }
  VTime second = winABS::create_surface("APL quit test", 160, 120)
  if second == 0 {
    return(ERR=["second create failed"][4])
  }
  user32::PostQuitMessage(0)
  out ":"
  out winABS::wait_until_closed(second)
  out ":"
  out winABS::destroy(second)
  return 0
}
"#;

#[test]
fn message_loop_closes_and_rejects_stale_handles_portable_and_native() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("message_loop.apl", WINDOWS_MESSAGE_LOOP_PROGRAM);
    let portable = run_bounded(apl().arg("run").arg(&source).args(["--", "-1", "0"]));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "0:0:true");
    let stale = run_bounded(apl().arg("run").arg(&source).args(["--", "-1", "1"]));
    assert!(!stale.status.success(), "retired window was accepted");
    assert!(String::from_utf8_lossy(&stale.stderr).contains("is unloaded"),
        "{}", String::from_utf8_lossy(&stale.stderr));

    let package = project.path("native_message_loop");
    let compiled = apl().arg("compile-native").arg(&source).arg(&package).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let executable = package.join("target/debug/message_loop_compiled_native.exe");
    let native = run_bounded(Command::new(&executable).args(["-1", "0"]));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "0:0:true");
    let stale = run_bounded(Command::new(&executable).args(["-1", "1"]));
    assert!(!stale.status.success(), "native execution accepted a retired window");
    assert!(String::from_utf8_lossy(&stale.stderr).contains("is unloaded"),
        "{}", String::from_utf8_lossy(&stale.stderr));
}

#[test]
fn explicit_windows_dll_layer_runs_through_portable_and_native_paths() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("windows_program.apl", EXPLICIT_WINDOWS_PROGRAM);

    let portable = apl()
        .current_dir(&project.root)
        .arg("run")
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        portable.status.success(),
        "{}",
        String::from_utf8_lossy(&portable.stderr)
    );
    let expected = "true:true:16755250:true:true:true:true";
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), expected);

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

    let executable = package.join("target").join("debug").join(format!(
        "windows_program_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));
    let native = Command::new(&executable).output().unwrap();
    assert!(
        native.status.success(),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(String::from_utf8(native.stdout).unwrap(), expected);
}

#[test]
fn command_routing_distinguishes_menu_accelerator_and_control() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("command_routing.apl", r#"include >> winABS
AVInt std::main() {
  List menu = [0, windows.WM_COMMAND, 5101, 0]
  List shortcut = [0, windows.WM_COMMAND, 70637, 0]
  List control = [0, windows.WM_COMMAND, 70637, 123]
  out winABS.is_menu_command(menu, 5101)
  out winABS.is_accelerator_command(shortcut, 5101)
  out winABS.command_identifier(shortcut) == 5101
  out winABS.command_notification(shortcut) == 1
  out winABS.is_menu_command(shortcut, 5101) == false
  out winABS.is_accelerator_command(menu, 5101) == false
  out winABS.is_accelerator_command(control, 5101) == false
  out winABS.is_menu_command(control, 5101) == false
  out winABS.is_accelerator_command(shortcut, 5102) == false
  out winABS.is_accelerator_command([], 5101) == false
  out winABS.is_accelerator_command([0, windows.WM_PAINT, 70637, 0], 5101) == false
  out winABS.is_accelerator_command([0, windows.WM_COMMAND, -1, 0], 65535) == false
  out winABS.is_accelerator_command([0, windows.WM_COMMAND, 4294967296, 0], 0) == false
  out winABS.is_accelerator_command([0, windows.WM_COMMAND, 131071, 0], 65535)
  out winABS.is_accelerator_command([0, windows.WM_COMMAND, 65536, 0], 0)
  out winABS.is_accelerator_command(shortcut, -1) == false
  out winABS.is_accelerator_command(shortcut, 65536) == false
  return 0
}
"#);
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    let expected = "true".repeat(17);
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), expected);
    let package = project.path("native_commands");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(package.join("target/debug/command_routing_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), expected);
}

#[test]
fn win32_pointer_results_are_opaque_capabilities() {
    let project = TestProject::new();
    project.build_module();
    let roundtrip = project.write_program(
        "windows_handle_roundtrip.apl",
        WINDOWS_HANDLE_ROUNDTRIP_PROGRAM,
    );
    let portable = apl()
        .current_dir(&project.root)
        .arg("run")
        .arg(&roundtrip)
        .output()
        .unwrap();
    assert!(
        portable.status.success(),
        "{}",
        String::from_utf8_lossy(&portable.stderr)
    );
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true");

    let forged = project.write_program(
        "forged_windows_pointer.apl",
        FORGED_WINDOWS_POINTER_PROGRAM,
    );
    let rejected = apl()
        .current_dir(&project.root)
        .arg("run")
        .arg(&forged)
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8_lossy(&rejected.stderr)
            .contains("foreign Ptr argument must be a live pointer/handle descriptor or 0")
    );
}

#[test]
fn accelerated_wait_times_out_translates_keys_and_consumes_quit() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("accelerated_wait.apl", include_str!("fixtures/windows_accelerated_wait.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(5));
    let package = project.path("native_wait");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(package.join("target/debug/accelerated_wait_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(5));
}

#[test]
fn winabs_utf16_matches_runtime_for_ascii_unicode_and_embedded_nul() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("utf16.apl", include_str!("fixtures/windows_utf16.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(6));

    let package = project.path("native_utf16");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(package.join("target/debug/utf16_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(6));
}

#[test]
fn window_timer_reaches_apl_and_can_be_stopped() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("windows_timer.apl", include_str!("fixtures/windows_timer.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(6));

    let package = project.path("native_timer");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(package.join("target/debug/windows_timer_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(6));
}

#[test]
fn raw_thread_and_event_imports_work_in_portable_and_native_modes() {
    let project = TestProject::new();
    project.build_modules(&["raw_memory", "windows"]);
    let source = project.write_program(
        "windows_thread_primitives.apl",
        include_str!("../../../examples/windows_thread_primitives.apl"),
    );
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    let expected = "true\n".repeat(17);
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), expected);

    let package = project.path("native_thread_primitives");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/windows_thread_primitives_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), expected);
}

#[test]
fn win32_pipe_output_handles_are_adopted_as_capabilities() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("pipe.apl", include_str!("fixtures/windows_adopt_pipe.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(8));

    let package = project.path("native_pipe");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/pipe_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(8));
}

#[test]
fn winabs_pipe_writes_reads_eof_and_closes_in_portable_and_native_modes() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("windows_pipe.apl", include_str!("../../../examples/windows_pipe.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    let expected = format!("{}true", "true\n".repeat(6));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), expected);

    let package = project.path("native_pipe_io");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/windows_pipe_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), expected);
}

#[test]
fn apl_process_capture_drains_both_pipes_before_waiting_for_exit() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("windows_process_capture.apl", include_str!("../../../examples/windows_process_capture.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true\n".repeat(5) + "true");

    let package = project.path("native_process_capture");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/windows_process_capture_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true\n".repeat(5) + "true");
}

#[test]
fn apl_process_pipes_limit_inheritance_and_round_trip_all_standard_streams() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("windows_process_piped.apl", include_str!("../../../examples/windows_process_piped.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    let expected = format!("{}true", "true\n".repeat(8));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), expected);

    let package = project.path("native_process_piped");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/windows_process_piped_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), expected);
}

#[test]
fn win32_process_launch_wait_and_cleanup_use_apl_owned_handles() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("process.apl", include_str!("fixtures/windows_launch_process.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(6));

    let package = project.path("native_process");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/process_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(6));
}

#[test]
fn reusable_backbuffer_draws_a_frame_in_apl_and_releases_gdi_handles() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("frame.apl", include_str!("fixtures/windows_backbuffer_frame.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(16));

    let package = project.path("native_frame");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/frame_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(16));
}

#[test]
fn callback_window_config_loads_and_releases_icon_in_apl() {
    let project = TestProject::new();
    project.build_module();
    let icon_path = project.path("window.ico");
    fs::write(&icon_path, minimal_icon()).unwrap();
    let source_text = include_str!("fixtures/windows_callback_icon.apl")
        .replace("@ICON_PATH@", &icon_path.display().to_string().replace('\\', "/"));
    let source = project.write_program("icon.apl", &source_text);
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(7));

    let package = project.path("native_icon");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/icon_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(7));
}

#[test]
fn configured_callback_surface_uses_apl_window_creation() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("config.apl", include_str!("fixtures/windows_configured_surface.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(5));

    let package = project.path("native_configured_surface");
    // Keep the MSVC object paths short: this generated package has a long
    // executable name, and link.exe fails when its build tree is nested here.
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/config_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(5));
}

#[test]
fn control_config_uses_apl_dll_layer_and_sets_child_id() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program("control.apl", include_str!("fixtures/windows_control_config.apl"));
    let portable = run_bounded(apl().current_dir(&project.root).arg("run").arg(&source));
    assert!(portable.status.success(), "{}", String::from_utf8_lossy(&portable.stderr));
    assert_eq!(String::from_utf8(portable.stdout).unwrap(), "true".repeat(4));

    let package = project.path("native_control");
    let target = project.path("t");
    let compiled = apl().current_dir(&project.root).arg("compile-native").arg(&source).arg(&package)
        .env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(compiled.status.success(), "{}", String::from_utf8_lossy(&compiled.stderr));
    let native = run_bounded(&mut Command::new(target.join("debug/control_compiled_native.exe")));
    assert!(native.status.success(), "{}", String::from_utf8_lossy(&native.stderr));
    assert_eq!(String::from_utf8(native.stdout).unwrap(), "true".repeat(4));
}

#[test]
#[cfg(windows)]
#[ignore = "superseded by the explicit windows/winABS DLL split"]
fn native_executable_embeds_and_loads_its_configured_icon() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program(
        "resource_icon.apl",
        r#"include >> windows
AVInt std::main() {
  VTime icon = windows::load_resource_icon(1, 16, 16)
  WindowConfig config = WindowConfig()
  config.title = "APL resource icon"
  config.width = 320
  config.height = 200
  config.icon = icon
  VTime window = config.create()
  AVBool created = window > 0
  windows::destroy_window(window)
  AVBool released = windows::destroy_icon(icon)
  out created and released
  return 0
}
"#,
    );
    fs::write(project.path("resource_icon.ico"), minimal_icon()).unwrap();
    fs::write(
        project.path("resource_icon.build.toml"),
        "format = 1\n\n[windows]\nicon = \"resource_icon.ico\"\n",
    )
    .unwrap();

    let package = project.path("resource_icon_package");
    let generated = apl()
        .current_dir(&project.root)
        .arg("build-native")
        .arg(&source)
        .arg(&package)
        .output()
        .unwrap();
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    let built = Command::new("cargo")
        .env_remove("CARGO_TARGET_DIR")
        .arg("build")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(package.join("Cargo.toml"))
        .current_dir(&package)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let executable = package.join("target").join("debug").join(format!(
        "resource_icon_compiled_native{}",
        std::env::consts::EXE_SUFFIX
    ));
    let output = Command::new(executable).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true");
}

#[test]
#[cfg(windows)]
#[ignore = "superseded by the explicit windows/winABS DLL split"]
fn destroyed_windows_capabilities_cannot_be_called_again() {
    let project = TestProject::new();
    project.build_module();
    let source = project.write_program(
        "revoked_procedure.apl",
        r#"include >> windows
AVInt std::main() {
  VTime library = windows::load_library("kernel32.dll")
  VTime procedure = windows::get_procedure(library, "GetCurrentProcessId", [], "U32")
  windows::close_library(library)
  windows::call(procedure, [])
  return 0
}
"#,
    );

    let output = apl()
        .current_dir(&project.root)
        .arg("run")
        .arg(&source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("is unloaded"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let source = project.write_program(
        "revoked_callback.apl",
        r#"include >> windows
AVInt std::main() {
  VTime callback = windows::create_callback(windows::CALLBACK_WNDPROC, 0)
  windows::destroy_callback(callback)
  windows::call(callback, [0, 0, 0, 0])
  return 0
}
"#,
    );
    let output = apl()
        .current_dir(&project.root)
        .arg("run")
        .arg(&source)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("is unloaded"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
