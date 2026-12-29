from pathlib import Path
import subprocess

source = Path("/mnt/d/veles/apl/build/selfhost-seed-final3/source/native_toolchain.apl").read_text()
values = ["APLNSELFHOST1:", "x86_64-unknown-linux-gnu", "0", source]
frame = b"\0APLIN1:" + str(len(values)).encode() + b":"
for value in values:
    encoded = value.encode()
    frame += str(len(encoded)).encode() + b":" + encoded

result = subprocess.run(
    ["/mnt/d/veles/apl/build/selfhost-seed-final3/target/release/apl_native_toolchain_compiled_native"],
    input=frame,
    capture_output=True,
)
print("code", result.returncode)
print("stdout_len", len(result.stdout))
print("stdout_head", repr(result.stdout[:500]))
print("stderr_head", repr(result.stderr[:500]))
