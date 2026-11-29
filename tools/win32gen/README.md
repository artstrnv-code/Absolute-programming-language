# Win32 declaration generator

`run.py` uses Microsoft's Win32Metadata package to generate APL `DLLfunc`
declarations. It pins the package version and SHA-256, extracts
`Windows.Win32.winmd`, converts the metadata to JSON with the small .NET 10
helper, and writes one `.apl` file per DLL. Python itself uses only the standard
library.

```powershell
python tools/win32gen/run.py --dll user32 --dll kernel32
# Or omit --dll to project every DLL in the metadata.
```

Output goes to `tools/win32gen/generated/`, with `report.json` listing every
skipped signature and its reason. `--name MessageBoxW` narrows a run to one
export. The output is separate from `libraries/windows.apl`: generated ABI
declarations still need review of handle ownership, structure layout, callbacks,
and OS availability before being shipped as the stable Windows library.

The current APL ABI covers integer widths, `Bool`, `Ptr`, and `Void` results.
The generator follows single-field Win32 typedefs and enums, maps pointer
parameters to `Ptr`, and rejects signatures it cannot represent. Its output
does not claim that every generated call is safe to invoke without a `winABS`
wrapper. Metadata source: [Microsoft Win32Metadata](https://github.com/microsoft/win32metadata),
licensed MIT for the metadata assemblies.
