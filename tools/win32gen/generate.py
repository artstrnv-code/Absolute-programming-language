"""Project Win32Metadata JSON into APL DLLfunc declarations.

The input is produced by MetadataDump. Unsupported ABI shapes are reported,
never silently converted to integers or pointers.
"""
import argparse
import json
import re
from collections import Counter, defaultdict
from pathlib import Path

PRIMITIVES = {
    "SByte": "I8", "Byte": "U8", "Int16": "I16", "UInt16": "U16",
    "Int32": "I32", "UInt32": "U32", "Int64": "I64", "UInt64": "U64",
    "IntPtr": "I64", "UIntPtr": "U64", "Char": "U16", "Void": "Void",
    "Single": None, "Double": None, "Boolean": None,
}
IDENT = re.compile(r"^[A-Za-z_][A-Za-z_0-9]*$")


def abi_type(name, aliases, seen=None):
    if name == "Windows.Win32.Foundation.BOOL":
        return "Bool"
    if name.startswith(("*", "&")):
        return None if "fnptr" in name else "Ptr"
    if name in PRIMITIVES:
        return PRIMITIVES[name]
    if name.endswith("[]") or name.startswith(("fnptr", "generic:", "typevar:", "methodvar:")):
        return None
    seen = seen or set()
    if name in seen or name not in aliases:
        return None
    return abi_type(aliases[name], aliases, seen | {name})


def generate(metadata, dll_filter=None, name_filter=None):
    groups = defaultdict(list)
    skipped = []
    seen = set()
    aliases = metadata["aliases"]
    for item in metadata["imports"]:
        dll = item["dll"].lower()
        name = item["name"]
        if dll_filter and dll not in dll_filter:
            continue
        if name_filter and name not in name_filter:
            continue
        reason = None
        if not dll.endswith(".dll") or not IDENT.fullmatch(dll[:-4]):
            reason = "unsupported DLL name"
        elif not IDENT.fullmatch(name) or item["entry"] != name:
            reason = "export name differs or is not an APL identifier"
        elif item["calling_convention"] not in ("Default", "StdCall"):
            reason = "unsupported calling convention"
        result = abi_type(item["result"], aliases)
        params = [abi_type(p, aliases) for p in item["parameters"]]
        if not reason and (result is None or any(p is None or p == "Void" for p in params)):
            reason = "unsupported ABI type"
        key = (dll, name)
        if not reason and key in seen:
            reason = "duplicate DLL export"
        if reason:
            skipped.append({"dll": dll, "name": name, "reason": reason,
                            "result": item["result"], "parameters": item["parameters"]})
            continue
        seen.add(key)
        signature = ", ".join(f"{type_name} arg{i}" for i, type_name in enumerate(params))
        groups[dll].append(f"DLLfunc {result} {dll[:-4]}::{name}({signature})")
    return groups, skipped


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("metadata", type=Path, help="JSON from MetadataDump")
    parser.add_argument("output_dir", type=Path)
    parser.add_argument("--dll", action="append", help="DLL basename, e.g. user32 (repeatable)")
    parser.add_argument("--name", action="append", help="Only this export (repeatable)")
    args = parser.parse_args()
    metadata = json.loads(args.metadata.read_text(encoding="utf-8"))
    dll_filter = {f"{x.lower().removesuffix('.dll')}.dll" for x in args.dll} if args.dll else None
    groups, skipped = generate(metadata, dll_filter, set(args.name) if args.name else None)
    args.output_dir.mkdir(parents=True, exist_ok=True)
    for dll, lines in sorted(groups.items()):
        content = "# Generated from Microsoft Win32Metadata. Review ownership before use.\n"
        content += f'include >> "{dll}"\n\n'
        content += "\n".join(sorted(lines)) + "\n"
        (args.output_dir / f"{dll[:-4]}.apl").write_text(content, encoding="utf-8")
    report = {"generated": {k: len(v) for k, v in sorted(groups.items())},
              "skipped_by_reason": dict(Counter(x["reason"] for x in skipped)),
              "skipped": skipped}
    (args.output_dir / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"generated {sum(map(len, groups.values()))} signatures in {len(groups)} DLLs; skipped {len(skipped)}")


if __name__ == "__main__":
    main()
