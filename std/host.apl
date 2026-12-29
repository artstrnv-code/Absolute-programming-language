# APL host boundary.
#
# This is the only standard-prelude layer that names host primitives directly.
# Public system libraries should call these APL functions instead of reaching
# into `std::...` themselves.  The primitive set is deliberately small: the
# APL runtime owns policy and composition, while the target backend owns only
# the operation that the operating system cannot express in APL yet.

# Module compilation imports these signatures without importing host bodies.
# The bodies are supplied by the runtime prelude when the final program is
# linked.  Keeping the list here makes the module boundary explicit and keeps
# target backends free to replace the implementations below.
List host.EXTERNAL_SYMBOLS = [
  ["host.cwd", "Func", 0]
  ["host.env", "Func", 1]
  ["host.os", "Func", 0]
  ["host.arch", "Func", 0]
  ["host.cpu_count", "Func", 0]
  ["host.pid", "Func", 0]
  ["host.hostname", "Func", 0]
  ["host.executable", "Func", 0]
  ["host.temp_dir", "Func", 0]
  ["host.path_separator", "Func", 0]
  ["host.fs_read", "Func", 1]
  ["host.fs_read_bytes", "Func", 1]
  ["host.fs_write", "Func", 2]
  ["host.fs_append", "Func", 2]
  ["host.fs_write_bytes", "Func", 2]
  ["host.fs_exists", "Func", 1]
  ["host.fs_canonicalize", "Func", 1]
  ["host.fs_mkdir", "Func", 1]
  ["host.fs_copy", "Func", 2]
  ["host.fs_remove", "Func", 1]
  ["host.fs_list", "Func", 1]
  ["host.fs_is_dir", "Func", 1]
  ["host.fs_size", "Func", 1]
  ["host.fs_rename", "Func", 2]
  ["host.fs_remove_all", "Func", 1]
  ["host.process_run", "Func", 4]
  ["host.net_connect", "Func", 2]
  ["host.net_tls_connect", "Func", 2]
  ["host.net_listen", "Func", 2]
  ["host.net_udp_bind", "Func", 2]
  ["host.net_accept", "Func", 1]
  ["host.net_send", "Func", 2]
  ["host.net_receive", "Func", 2]
  ["host.net_udp_send_to", "Func", 4]
  ["host.net_udp_receive_from", "Func", 2]
  ["host.net_close", "Func", 1]
  ["host.net_set_timeout", "Func", 2]
  ["host.timer_start", "Func", 0]
  ["host.timer_stop", "Func", 0]
  ["host.timer_elapsed", "Func", 0]
  ["host.now_utc", "Func", 0]
  ["host.data_getline", "Func", 2]
  ["host.data_count", "Func", 1]
]

# Process and machine information.
func anys VTime host.cwd() {
  return std::sys_cwd()
}

func anys VTime host.env(AVStr name) {
  return std::sys_env(name)
}

func AVStr host.os() {
  return std::sys_os()
}

func AVStr host.arch() {
  return std::sys_arch()
}

func AVInt host.cpu_count() {
  return std::sys_cpu_count()
}

func AVInt host.pid() {
  return std::sys_pid()
}

func AVStr host.hostname() {
  return std::sys_hostname()
}

func AVStr host.executable() {
  return std::sys_executable()
}

func AVStr host.temp_dir() {
  return std::sys_temp_dir()
}

func AVStr host.path_separator() {
  return std::sys_path_separator()
}

# Time primitives.  The public timer/datetime libraries call these wrappers;
# VM policy remains APL-owned while the monotonic/UTC clock stays in the host.
func anys VTime host.timer_start() {
  return std::timer_start()
}

func anys VTime host.timer_stop() {
  return std::timer_stop()
}

func anys VTime host.timer_elapsed() {
  return std::timer_elapsed()
}

func anys VTime host.now_utc() {
  return std::now_utc()
}

# APD runtime readers.  They parse declaration-shaped records but never
# execute source from the data file.
func anys VTime host.data_getline(AVInt index, AVStr path) {
  return std::data_getline(index, path)
}

func AVInt host.data_count(AVStr path) {
  return std::data_count(path)
}

# Filesystem primitives.
func anys VTime host.fs_read(AVStr path) {
  return std::fs_read(path)
}

func anys VTime host.fs_read_bytes(AVStr path) {
  return std::fs_read_bytes(path)
}

func anys VTime host.fs_write(AVStr path, AVStr text) {
  return std::fs_write(path, text)
}

func anys VTime host.fs_append(AVStr path, AVStr text) {
  return std::fs_append(path, text)
}

func anys VTime host.fs_write_bytes(AVStr path, AVBytes value) {
  return std::fs_write_bytes(path, value)
}

func anys VTime host.fs_exists(AVStr path) {
  return std::fs_exists(path)
}

func anys VTime host.fs_canonicalize(AVStr path) {
  return std::fs_canonicalize(path)
}

func anys VTime host.fs_mkdir(AVStr path) {
  return std::fs_mkdir(path)
}

func anys VTime host.fs_copy(AVStr source, AVStr target) {
  return std::fs_copy(source, target)
}

func anys VTime host.fs_remove(AVStr path) {
  return std::fs_remove(path)
}

func anys VTime host.fs_list(AVStr path) {
  return std::fs_list(path)
}

func anys VTime host.fs_is_dir(AVStr path) {
  return std::fs_is_dir(path)
}

func anys VTime host.fs_size(AVStr path) {
  return std::fs_size(path)
}

func anys VTime host.fs_rename(AVStr source, AVStr target) {
  return std::fs_rename(source, target)
}

func anys VTime host.fs_remove_all(AVStr path) {
  return std::fs_remove_all(path)
}

# Synchronous process execution.
func anys VTime host.process_run(AVStr program, List arguments, AVStr payload, AVStr working_directory) {
  return std::process_run(program, arguments, payload, working_directory)
}

# Raw networking primitives.
func anys VTime host.net_connect(AVStr host_name, AVInt port) {
  return std::net_connect(host_name, port)
}

func anys VTime host.net_tls_connect(AVStr host_name, AVInt port) {
  return std::net_tls_connect(host_name, port)
}

func anys VTime host.net_listen(AVStr host_name, AVInt port) {
  return std::net_listen(host_name, port)
}

func anys VTime host.net_udp_bind(AVStr host_name, AVInt port) {
  return std::net_udp_bind(host_name, port)
}

func anys VTime host.net_accept(AVInt listener) {
  return std::net_accept(listener)
}

func anys VTime host.net_send(AVInt socket, AVBytes payload) {
  return std::net_send(socket, payload)
}

func anys VTime host.net_receive(AVInt socket, AVInt limit) {
  return std::net_receive(socket, limit)
}

func anys VTime host.net_udp_send_to(AVInt socket, AVStr host_name, AVInt port, AVBytes payload) {
  return std::net_udp_send_to(socket, host_name, port, payload)
}

func anys VTime host.net_udp_receive_from(AVInt socket, AVInt limit) {
  return std::net_udp_receive_from(socket, limit)
}

func AVBool host.net_close(AVInt socket) {
  return std::net_close(socket)
}

func AVBool host.net_set_timeout(AVInt socket, AVInt milliseconds) {
  return std::net_set_timeout(socket, milliseconds)
}
