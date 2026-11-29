"""Download pinned Microsoft metadata and generate APL Win32 declarations."""
import argparse
import hashlib
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
VERSION = "71.0.45-preview"
URL = ("https://api.nuget.org/v3-flatcontainer/"
       f"microsoft.windows.sdk.win32metadata/{VERSION}/"
       f"microsoft.windows.sdk.win32metadata.{VERSION}.nupkg")
SHA256 = "c26f8ac7190dcd5599d074b534c5e2c1860cca84e107a63090ac22aceb7ad556"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dll", action="append", help="Limit to DLL basename (repeatable)")
    parser.add_argument("--name", action="append", help="Limit to export name (repeatable)")
    parser.add_argument("--output-dir", type=Path, default=HERE / "generated")
    args = parser.parse_args()
    cache = HERE / ".cache"
    cache.mkdir(exist_ok=True)
    package = cache / f"win32metadata-{VERSION}.nupkg"
    if not package.exists():
        print(f"downloading {URL}", flush=True)
        urllib.request.urlretrieve(URL, package)
    digest = hashlib.sha256(package.read_bytes()).hexdigest()
    if digest != SHA256:
        raise SystemExit(f"Win32Metadata checksum mismatch: {digest}")
    winmd = cache / "Windows.Win32.winmd"
    if not winmd.exists():
        with zipfile.ZipFile(package) as archive:
            winmd.write_bytes(archive.read("Windows.Win32.winmd"))
    manifest = cache / "metadata.json"
    project = HERE / "MetadataDump.csproj"
    subprocess.run(["dotnet", "build", str(project), "-v:q"], check=True)
    extractor = HERE / "bin" / "Debug" / "net10.0" / ("MetadataDump.exe" if sys.platform == "win32" else "MetadataDump")
    subprocess.run([str(extractor), str(winmd), str(manifest)], check=True)
    command = [sys.executable, str(HERE / "generate.py"), str(manifest), str(args.output_dir)]
    for dll in args.dll or []:
        command += ["--dll", dll]
    for name in args.name or []:
        command += ["--name", name]
    subprocess.run(command, check=True)


if __name__ == "__main__":
    main()
