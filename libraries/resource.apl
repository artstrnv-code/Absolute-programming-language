# Read-only static resources embedded by the native build.
# Names are logical project-relative paths, for example `assets/logo.png`.
# The public facade prefixes them with resource:// so ordinary fs paths keep
# their existing meaning.

func anys VTime resource.uri(AVStr name) {
  return std::join(["resource://", name], "")
}

func anys VTime resource.read(AVStr name) {
  return host::fs_read(resource::uri(name))
}

func anys VTime resource.read_bytes(AVStr name) {
  return host::fs_read_bytes(resource::uri(name))
}

func anys Bool resource.exists(AVStr name) {
  return host::fs_exists(resource::uri(name))
}

func anys VTime resource.size(AVStr name) {
  return host::fs_size(resource::uri(name))
}

func anys VTime resource.list(AVStr prefix) {
  return host::fs_list(resource::uri(prefix))
}
