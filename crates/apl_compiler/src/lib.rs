use std::{
    collections::BTreeSet,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

mod diagnostics;
pub use diagnostics::{misspelled_declarations, render_source_diagnostic, syntax_diagnostics};

// Keep the embedded standard prelude in sync with every builtin contract.
pub const RUNTIME_PRELUDE: &str = include_str!("../../../std/runtime.apl");
pub const LEXER_PRELUDE: &str = include_str!("../../../std/lexer.apl");
pub const PARSER_PRELUDE: &str = include_str!("../../../std/parser.apl");
pub const RAW_MEMORY_PRELUDE: &str = include_str!("../../../std/raw_memory.apl");
pub const DLL_PRELUDE: &str = include_str!("../../../std/dll.apl");
pub const STRUCTURES_PRELUDE: &str = include_str!("../../../std/structures.apl");
pub const CLASSES_PRELUDE: &str = include_str!("../../../std/classes.apl");
pub const CHECKER_PRELUDE: &str = include_str!("../../../std/checker.apl");
pub const IR_PRELUDE: &str = include_str!("../../../std/ir.apl");
pub const LINKER_PRELUDE: &str = include_str!("../../../std/linker.apl");
pub const VERIFIER_PRELUDE: &str = include_str!("../../../std/verifier.apl");
pub const VM_PRELUDE: &str = include_str!("../../../std/vm.apl");
pub const ARTIFACT_PRELUDE: &str = include_str!("../../../std/artifact.apl");
pub const NATIVE_PRELUDE: &str = include_str!("../../../std/native.apl");
pub const ABI_PRELUDE: &str = include_str!("../../../std/abi.apl");
pub const ASSEMBLY_PRELUDE: &str = include_str!("../../../std/assembly.apl");
pub const BOOTSTRAP_PRELUDE: &str = include_str!("../../../std/bootstrap.apl");
pub const STANDARD_PRELUDE: &str = concat!(
    include_str!("../../../std/runtime.apl"),
    "\n\n",
    include_str!("../../../std/lexer.apl"),
    "\n\n",
    include_str!("../../../std/parser.apl"),
    "\n\n",
    include_str!("../../../std/raw_memory.apl"),
    "\n\n",
    include_str!("../../../std/dll.apl"),
    "\n\n",
    include_str!("../../../std/structures.apl"),
    "\n\n",
    include_str!("../../../std/classes.apl"),
    "\n\n",
    include_str!("../../../std/checker.apl"),
    "\n\n",
    include_str!("../../../std/ir.apl"),
    "\n\n",
    include_str!("../../../std/linker.apl"),
    "\n\n",
    include_str!("../../../std/verifier.apl"),
    "\n\n",
    include_str!("../../../std/vm.apl"),
    "\n\n",
    include_str!("../../../std/artifact.apl"),
    "\n\n",
    include_str!("../../../std/native.apl"),
    "\n\n",
    include_str!("../../../std/abi.apl"),
    "\n\n",
    include_str!("../../../std/assembly.apl"),
    "\n\n",
    include_str!("../../../std/bootstrap.apl")
);

const BOOTSTRAP_COMPILER_PROTOCOL: &str = "APLCOMP2:";
const BOOTSTRAP_COMPILER_LIBRARY_REQUEST: &str = "APLCREQ1:";
const NATIVE_COMPILER_PROTOCOL: &str = "APLNATIVE1:";
const NATIVE_COMPILER_REQUEST: &str = "APLNREQ1:";
const LEGACY_BOOTSTRAP_COMPILER_OK: &str = "APLCOMP1:O";
const LEGACY_BOOTSTRAP_COMPILER_ERROR: &str = "APLCOMP1:E";
const LINKED_RUN_PROTOCOL: &str = "APLRUN2:";
const LINKED_ARTIFACT_PROTOCOL: &str = "APLLINK3:";
pub const NATIVE_IR_PROTOCOL: &str = "APLLOW1:";
pub const NATIVE_ABI_PROTOCOL: &str = "APLABI1:";
pub const WINDOWS_X64_TARGET: &str = "x86_64-pc-windows-msvc";
pub const LINUX_X64_TARGET: &str = "x86_64-unknown-linux-gnu";
const LEGACY_LINKED_ARTIFACT_PROTOCOL: &str = "APLLINK2:";
const LIBRARY_DISCOVERY_PROTOCOL: &str = "APLLIB1:";
const NATIVE_INPUT_PROTOCOL: &[u8] = b"\0APLIN1:";
const LIBRARY_DIRECTORY: &str = "libraries";
const LIBRARY_EXTENSION: &str = "aplmod";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOutput {
    pub package_dir: PathBuf,
    pub package_name: String,
    pub ir_path: PathBuf,
    pub manifest_path: PathBuf,
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedBuildOutput {
    pub package_dir: PathBuf,
    pub package_name: String,
    pub artifact_path: PathBuf,
    pub manifest_path: PathBuf,
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeBuildOutput {
    pub package_dir: PathBuf,
    pub package_name: String,
    pub assembly_path: PathBuf,
    pub manifest_path: PathBuf,
    pub source_path: PathBuf,
    pub target: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct WindowsResourceConfig {
    icon_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkedRunStatus {
    Ok,
    Stop,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedRunReport {
    pub status: LinkedRunStatus,
    pub output: Vec<String>,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedLibrary {
    pub name: String,
    pub artifact: String,
}

#[derive(Debug)]
pub enum CompileError {
    Io(std::io::Error),
    Ir(apl_ir::IrError),
    Parse(apl_parser::ParseError),
    Check(apl_core::CheckError),
    Runtime(apl_runtime::RuntimeError),
    Bootstrap(String),
    LibraryNotFound {
        name: String,
        searched: Vec<PathBuf>,
    },
}

impl From<std::io::Error> for CompileError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<apl_parser::ParseError> for CompileError {
    fn from(error: apl_parser::ParseError) -> Self {
        Self::Parse(error)
    }
}

impl From<apl_ir::IrError> for CompileError {
    fn from(error: apl_ir::IrError) -> Self {
        Self::Ir(error)
    }
}

impl From<apl_core::CheckError> for CompileError {
    fn from(error: apl_core::CheckError) -> Self {
        Self::Check(error)
    }
}

impl From<apl_runtime::RuntimeError> for CompileError {
    fn from(error: apl_runtime::RuntimeError) -> Self {
        Self::Runtime(error)
    }
}

pub fn compile_linked_artifact(source: &str) -> Result<String, CompileError> {
    compile_linked_artifact_with_module(RUNTIME_PRELUDE, source)
}

pub fn compile_linked_artifact_with_module(
    module_source: &str,
    source: &str,
) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(
        LINKED_COMPILE_BRIDGE,
        vec![module_source.to_owned(), source.to_owned()],
    )?;
    bootstrap_stdout_artifact(output, "linked artifact")
}

pub fn compile_module_artifact(source: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(MODULE_COMPILE_BRIDGE, vec![source.to_owned()])?;
    bootstrap_stdout_artifact(output, "module artifact")
}

pub fn compile_module_artifact_with_libraries(
    source: &str,
    libraries: &[NamedLibrary],
) -> Result<String, CompileError> {
    let mut input = Vec::with_capacity(libraries.len() * 2 + 2);
    input.push(libraries.len().to_string());
    for library in libraries {
        input.push(library.name.clone());
        input.push(library.artifact.clone());
    }
    input.push(source.to_owned());
    let output = run_bootstrap_bridge(DEPENDENT_MODULE_COMPILE_BRIDGE, input)?;
    bootstrap_stdout_artifact(output, "module artifact")
}

pub fn compile_standard_module_artifact() -> Result<String, CompileError> {
    compile_module_artifact_sources(&[
        RUNTIME_PRELUDE,
        LEXER_PRELUDE,
        PARSER_PRELUDE,
        RAW_MEMORY_PRELUDE,
        DLL_PRELUDE,
        STRUCTURES_PRELUDE,
        CLASSES_PRELUDE,
        CHECKER_PRELUDE,
        IR_PRELUDE,
        LINKER_PRELUDE,
        VERIFIER_PRELUDE,
        VM_PRELUDE,
        ARTIFACT_PRELUDE,
        NATIVE_PRELUDE,
        ABI_PRELUDE,
        ASSEMBLY_PRELUDE,
        BOOTSTRAP_PRELUDE,
    ])
}

pub fn compile_module_artifact_sources(sources: &[&str]) -> Result<String, CompileError> {
    let mut input = Vec::with_capacity(sources.len() + 1);
    input.push(sources.len().to_string());
    input.extend(sources.iter().map(|source| (*source).to_owned()));

    let output = run_bootstrap_bridge(MODULE_SOURCES_COMPILE_BRIDGE, input)?;
    bootstrap_stdout_artifact(output, "module artifact")
}

pub fn emit_standard_module_artifact_file(output_path: &Path) -> Result<(), CompileError> {
    fs::write(output_path, compile_standard_module_artifact()?)?;
    Ok(())
}

pub fn compile_bootstrap_compiler_artifact() -> Result<String, CompileError> {
    let standard_module = compile_standard_module_artifact()?;
    let runtime_module = compile_module_artifact(RUNTIME_PRELUDE)?;
    let driver = render_bootstrap_compiler_driver(&runtime_module);
    compile_linked_artifact_with_precompiled_module(&standard_module, &driver)
}

pub fn compile_native_toolchain_artifact() -> Result<String, CompileError> {
    let standard_module = compile_standard_module_artifact()?;
    let runtime_module = compile_module_artifact(RUNTIME_PRELUDE)?;
    let driver = render_native_toolchain_driver(&runtime_module);
    compile_linked_artifact_with_precompiled_module(&standard_module, &driver)
}

pub fn emit_bootstrap_compiler_artifact_file(output_path: &Path) -> Result<(), CompileError> {
    fs::write(output_path, compile_bootstrap_compiler_artifact()?)?;
    Ok(())
}

pub fn compile_linked_artifact_with_bootstrap_compiler(
    compiler_artifact: &str,
    source: &str,
) -> Result<String, CompileError> {
    compile_linked_artifact_with_bootstrap_compiler_and_libraries(compiler_artifact, source, &[])
}

pub fn compile_linked_artifact_with_bootstrap_compiler_and_libraries(
    compiler_artifact: &str,
    source: &str,
    libraries: &[NamedLibrary],
) -> Result<String, CompileError> {
    let output = run_linked_artifact(
        compiler_artifact,
        bootstrap_compiler_input(source, libraries),
    )?;
    parse_bootstrap_compiler_output(&output.stdout)
}

pub fn compile_linked_artifact_with_native_compiler(
    compiler_executable: &Path,
    source: &str,
) -> Result<String, CompileError> {
    compile_linked_artifact_with_native_compiler_and_libraries(compiler_executable, source, &[])
}

pub fn compile_linked_artifact_with_native_compiler_and_libraries(
    compiler_executable: &Path,
    source: &str,
    libraries: &[NamedLibrary],
) -> Result<String, CompileError> {
    let output = run_native_compiler_process(
        compiler_executable,
        &bootstrap_compiler_input(source, libraries),
    )?;
    parse_bootstrap_compiler_output(&output)
}

pub fn compile_assembly_with_native_toolchain(
    compiler_executable: &Path,
    source: &str,
    target: &str,
) -> Result<String, CompileError> {
    compile_assembly_with_native_toolchain_and_libraries(compiler_executable, source, target, &[])
}

pub fn compile_assembly_with_native_toolchain_and_libraries(
    compiler_executable: &Path,
    source: &str,
    target: &str,
    libraries: &[NamedLibrary],
) -> Result<String, CompileError> {
    let input = native_compiler_input(source, target, libraries);
    let output = run_native_compiler_process(compiler_executable, &input)?;
    parse_native_compiler_output(&output)
}

fn run_native_compiler_process(
    compiler_executable: &Path,
    values: &[String],
) -> Result<String, CompileError> {
    let input = encode_native_input(values);
    let mut child = Command::new(compiler_executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            CompileError::Bootstrap(format!(
                "failed to start native APL compiler `{}`: {error}",
                compiler_executable.display()
            ))
        })?;
    child
        .stdin
        .take()
        .ok_or_else(|| CompileError::Bootstrap("native compiler stdin unavailable".to_owned()))?
        .write_all(&input)?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        return Err(CompileError::Bootstrap(format!(
            "native APL compiler exited with {}{}{}",
            output.status,
            if diagnostic.is_empty() { "" } else { ": " },
            diagnostic.trim_end()
        )));
    }
    let stdout = String::from_utf8(output.stdout).map_err(|_| {
        CompileError::Bootstrap("native APL compiler emitted non-UTF-8 output".to_owned())
    })?;
    Ok(stdout)
}

pub fn emit_linked_artifact_with_native_compiler_file(
    compiler_executable: &Path,
    source_path: &Path,
    output_path: &Path,
) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let libraries = resolve_named_libraries(source_path, &source)?;
    let source = source_with_resolved_library_includes(&source, &libraries)?;
    let artifact = compile_linked_artifact_with_native_compiler_and_libraries(
        compiler_executable,
        &source,
        &libraries,
    )?;
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn emit_assembly_with_native_toolchain_file(
    compiler_executable: &Path,
    source_path: &Path,
    target: &str,
    output_path: &Path,
) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let libraries = resolve_named_libraries(source_path, &source)?;
    let source = source_with_resolved_library_includes(&source, &libraries)?;
    let assembly = compile_assembly_with_native_toolchain_and_libraries(
        compiler_executable,
        &source,
        target,
        &libraries,
    )?;
    fs::write(output_path, assembly)?;
    Ok(())
}

pub fn emit_linked_artifact_with_bootstrap_compiler_file(
    compiler_path: &Path,
    source_path: &Path,
    output_path: &Path,
) -> Result<(), CompileError> {
    let compiler = fs::read_to_string(compiler_path)?;
    let source = fs::read_to_string(source_path)?;
    let libraries = resolve_named_libraries(source_path, &source)?;
    let source = source_with_resolved_library_includes(&source, &libraries)?;
    let artifact = compile_linked_artifact_with_bootstrap_compiler_and_libraries(
        &compiler, &source, &libraries,
    )?;
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn emit_module_artifact_file(
    source_path: &Path,
    output_path: &Path,
) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let libraries = resolve_named_libraries(source_path, &source)?;
    let artifact = if libraries.is_empty() {
        compile_module_artifact(&source)?
    } else {
        compile_module_artifact_with_libraries(&source, &libraries)?
    };
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn extend_module_artifact(module_artifact: &str, source: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(
        MODULE_EXTEND_BRIDGE,
        vec![module_artifact.to_owned(), source.to_owned()],
    )?;
    bootstrap_stdout_artifact(output, "module artifact")
}

pub fn emit_extended_module_artifact_file(
    module_path: &Path,
    source_path: &Path,
    output_path: &Path,
) -> Result<(), CompileError> {
    let module = fs::read_to_string(module_path)?;
    let source = fs::read_to_string(source_path)?;
    let artifact = extend_module_artifact(&module, &source)?;
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn compile_linked_artifact_with_precompiled_module(
    module_artifact: &str,
    source: &str,
) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(
        LINKED_MODULE_COMPILE_BRIDGE,
        vec![module_artifact.to_owned(), source.to_owned()],
    )?;
    bootstrap_stdout_artifact(output, "linked artifact")
}

pub fn compile_linked_artifact_with_libraries(
    source: &str,
    libraries: &[NamedLibrary],
) -> Result<String, CompileError> {
    let mut input = Vec::with_capacity(libraries.len() * 2 + 3);
    input.push(RUNTIME_PRELUDE.to_owned());
    input.push(libraries.len().to_string());
    for library in libraries {
        input.push(library.name.clone());
        input.push(library.artifact.clone());
    }
    input.push(source.to_owned());

    let output = run_bootstrap_bridge(LINKED_LIBRARIES_COMPILE_BRIDGE, input)?;
    bootstrap_stdout_artifact(output, "linked artifact")
}

pub fn requested_external_libraries(source: &str) -> Result<Vec<String>, CompileError> {
    let output = run_bootstrap_bridge(LIBRARY_DISCOVERY_BRIDGE, vec![source.to_owned()])?;
    parse_library_discovery_output(&output.stdout)
}

pub fn resolve_named_libraries(
    source_path: &Path,
    source: &str,
) -> Result<Vec<NamedLibrary>, CompileError> {
    Ok(resolve_named_libraries_with_paths(source_path, requested_external_libraries(source)?)?
        .into_iter().map(|(library, _)| library).collect())
}

fn resolve_named_libraries_with_paths(
    source_path: &Path,
    names: Vec<String>,
) -> Result<Vec<(NamedLibrary, PathBuf)>, CompileError> {
    let executable = env::current_exe().ok();
    let library_directories = library_search_directories(source_path, executable.as_deref());
    let mut libraries = Vec::new();
    let mut visiting = Vec::new();
    let mut resolved = BTreeSet::new();
    for name in names {
        resolve_named_library(
            &name,
            &library_directories,
            &mut visiting,
            &mut resolved,
            &mut libraries,
        )?;
    }
    Ok(libraries)
}

fn resolve_named_library(
    name: &str,
    library_directories: &[PathBuf],
    visiting: &mut Vec<String>,
    resolved: &mut BTreeSet<String>,
    libraries: &mut Vec<(NamedLibrary, PathBuf)>,
) -> Result<(), CompileError> {
    if resolved.contains(name) {
        return Ok(());
    }
    if let Some(index) = visiting.iter().position(|candidate| candidate == name) {
        let mut cycle = visiting[index..].to_vec();
        cycle.push(name.to_owned());
        return Err(CompileError::Bootstrap(format!(
            "library dependency cycle: {}",
            cycle.join(" -> ")
        )));
    }

    let mut found = None;
    let mut searched = Vec::new();
    for directory in library_directories {
        let path = directory.join(format!("{name}.{LIBRARY_EXTENSION}"));
        searched.push(path.clone());
        match fs::read_to_string(&path) {
            Ok(artifact) => {
                found = Some((path, artifact));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(CompileError::Io(error)),
        }
    }
    let Some((artifact_path, artifact)) = found else {
        return Err(CompileError::LibraryNotFound {
            name: name.to_owned(),
            searched,
        });
    };

    visiting.push(name.to_owned());
    for dependency in library_dependencies(&artifact_path, name)? {
        resolve_named_library(
            &dependency,
            library_directories,
            visiting,
            resolved,
            libraries,
        )?;
    }
    visiting.pop();
    resolved.insert(name.to_owned());
    libraries.push((NamedLibrary { name: name.to_owned(), artifact }, artifact_path));
    Ok(())
}

/// Expands APL library source into a train program before it is encoded as IR.
/// The resulting program needs no library files at execution time.
pub fn prepare_thread_program_for_source(
    source_path: &Path,
    source: &str,
) -> Result<apl_core::Program, CompileError> {
    let parsed = apl_parser::parse_program(source)?;
    let names = parsed.statements.iter().filter_map(|statement| match statement {
        apl_core::Statement::Include(name) if !name.ends_with(".dll") => Some(Ok(name.clone())),
        apl_core::Statement::Include(name) => Some(Err(CompileError::Bootstrap(format!(
            "thread programs do not support DLL import `{name}` yet"
        )))),
        _ => None,
    }).collect::<Result<Vec<_>, _>>()?;
    let libraries = resolve_named_libraries_with_paths(source_path, names)?;
    let program_library_names = libraries.iter().map(|(library, _)| library.name.clone())
        .collect::<BTreeSet<_>>();
    let directories = library_search_directories(source_path, env::current_exe().ok().as_deref());
    let mut statements = Vec::new();
    for (library, artifact_path) in libraries {
        let candidates = directories.iter().flat_map(|directory| [
            directory.join("source").join(format!("{}.apl", library.name)),
            directory.join(format!("{}.apl", library.name)),
        ]).collect::<Vec<_>>();
        let source_path = candidates.iter().find(|path| path.is_file()).ok_or_else(||
            CompileError::Bootstrap(format!(
                "thread import `{}` needs APL source in the library search path (artifact `{}`)",
                library.name, artifact_path.display()
            )))?;
        let library_source = fs::read_to_string(source_path)?;
        let library_program = apl_parser::parse_program(&library_source)?;
        for statement in library_program.statements {
            match statement {
                apl_core::Statement::Include(name) if name.ends_with(".dll") =>
                    return Err(CompileError::Bootstrap(format!(
                        "thread import `{}` requires unsupported DLL `{name}`",
                        library.name
                    ))),
                apl_core::Statement::Include(name) => {
                    if !program_library_names.contains(&name) {
                        return Err(CompileError::Bootstrap(format!(
                            "thread import `{}` requires undeclared dependency `{name}`",
                            library.name
                        )));
                    }
                },
                apl_core::Statement::FunctionDecl(_)
                | apl_core::Statement::VariableDecl(_)
                | apl_core::Statement::ListDecl(_)
                | apl_core::Statement::DictDecl(_) => statements.push(statement),
                other => return Err(CompileError::Bootstrap(format!(
                    "thread import `{}` does not support library declaration `{other:?}`",
                    library.name
                ))),
            }
        }
    }
    statements.extend(parsed.statements.into_iter().filter(|statement|
        !matches!(statement, apl_core::Statement::Include(_))));
    let program = apl_core::Program::new(statements);
    apl_runtime::compile_thread_program(&program)?;
    Ok(program)
}

fn library_dependencies(
    artifact_path: &Path,
    expected_name: &str,
) -> Result<Vec<String>, CompileError> {
    let metadata_path = artifact_path.with_file_name(format!("{expected_name}.metadata.toml"));
    let source = match fs::read_to_string(&metadata_path) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(CompileError::Io(error)),
    };
    let metadata = source.parse::<toml::Table>().map_err(|error| {
        CompileError::Bootstrap(format!(
            "invalid library metadata `{}`: {error}",
            metadata_path.display()
        ))
    })?;
    if metadata.get("format").and_then(toml::Value::as_integer) != Some(1) {
        return Err(CompileError::Bootstrap(format!(
            "library metadata `{}` requires format = 1",
            metadata_path.display()
        )));
    }
    if metadata.get("name").and_then(toml::Value::as_str) != Some(expected_name) {
        return Err(CompileError::Bootstrap(format!(
            "library metadata `{}` does not describe `{expected_name}`",
            metadata_path.display()
        )));
    }
    let namespace = metadata
        .get("namespace")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| {
            CompileError::Bootstrap(format!(
                "library metadata `{}` requires a namespace",
                metadata_path.display()
            ))
        })?;
    if !library_name_is_safe(namespace) {
        return Err(CompileError::Bootstrap(format!(
            "library metadata `{}` contains invalid namespace `{namespace}`",
            metadata_path.display()
        )));
    }
    let dependencies = metadata
        .get("dependencies")
        .and_then(toml::Value::as_array)
        .ok_or_else(|| {
            CompileError::Bootstrap(format!(
                "library metadata `{}` requires a dependencies array",
                metadata_path.display()
            ))
        })?;
    let mut output = Vec::with_capacity(dependencies.len());
    for dependency in dependencies {
        let dependency = dependency.as_str().ok_or_else(|| {
            CompileError::Bootstrap(format!(
                "library metadata `{}` contains a non-string dependency",
                metadata_path.display()
            ))
        })?;
        if !library_name_is_safe(dependency) {
            return Err(CompileError::Bootstrap(format!(
                "library metadata `{}` contains invalid dependency `{dependency}`",
                metadata_path.display()
            )));
        }
        if output.iter().any(|existing| existing == dependency) {
            return Err(CompileError::Bootstrap(format!(
                "library metadata `{}` repeats dependency `{dependency}`",
                metadata_path.display()
            )));
        }
        output.push(dependency.to_owned());
    }
    Ok(output)
}

fn library_name_is_safe(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|part| {
            let mut characters = part.chars();
            characters
                .next()
                .is_some_and(|character| character == '_' || character.is_ascii_alphabetic())
                && characters.all(|character| character == '_' || character.is_ascii_alphanumeric())
        })
}

fn source_with_resolved_library_includes(
    source: &str,
    libraries: &[NamedLibrary],
) -> Result<String, CompileError> {
    let requested = requested_external_libraries(source)?
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut prefix = String::new();
    for library in libraries {
        if !requested.contains(&library.name) {
            prefix.push_str("include >> ");
            prefix.push_str(&library.name);
            prefix.push('\n');
        }
    }
    if prefix.is_empty() {
        return Ok(source.to_owned());
    }
    prefix.push_str(source);
    Ok(prefix)
}

fn library_search_directories(source_path: &Path, executable_path: Option<&Path>) -> Vec<PathBuf> {
    let source_directory = source_path.parent().unwrap_or_else(|| Path::new("."));
    let local = source_directory.join(LIBRARY_DIRECTORY);
    let mut directories = vec![local.clone()];

    if let Some(installed) = executable_path
        .and_then(Path::parent)
        .map(|directory| directory.join(LIBRARY_DIRECTORY))
    {
        if installed != local {
            directories.push(installed);
        }
    }

    if let Some(workspace) = executable_path.and_then(|path| {
        path.ancestors()
            .find(|ancestor| {
                ancestor.join("Cargo.toml").is_file()
                    && ancestor.join("crates/apl_runtime").is_dir()
            })
            .map(|ancestor| ancestor.join(LIBRARY_DIRECTORY))
    }) {
        let generated = workspace
            .parent()
            .expect("workspace library directory has a parent")
            .join("build")
            .join(LIBRARY_DIRECTORY);
        if !directories.contains(&generated) {
            directories.push(generated);
        }
        if !directories.contains(&workspace) {
            directories.push(workspace);
        }
    }

    directories
}

pub fn compile_linked_artifact_for_source(
    source_path: &Path,
    source: &str,
) -> Result<String, CompileError> {
    let program = apl_parser::parse_program(source)?;
    apl_core::validate_executable_structure(&program)?;
    let libraries = resolve_named_libraries(source_path, source)?;
    let source = source_with_resolved_library_includes(source, &libraries)?;
    if libraries.is_empty() {
        compile_linked_artifact(&source)
    } else {
        compile_linked_artifact_with_libraries(&source, &libraries)
    }
}

pub fn emit_linked_artifact_with_module_file(
    module_path: &Path,
    source_path: &Path,
    output_path: &Path,
) -> Result<(), CompileError> {
    let module = fs::read_to_string(module_path)?;
    let source = fs::read_to_string(source_path)?;
    let artifact = compile_linked_artifact_with_precompiled_module(&module, &source)?;
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn emit_linked_artifact_file(
    source_path: &Path,
    output_path: &Path,
) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let artifact = compile_linked_artifact_for_source(source_path, &source)?;
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn run_linked_artifact(
    artifact: &str,
    input: Vec<String>,
) -> Result<apl_runtime::RunOutput, CompileError> {
    run_linked_artifact_with_arguments(artifact, input, &[])
}

pub fn run_linked_artifact_with_arguments(
    artifact: &str,
    input: Vec<String>,
    arguments: &[String],
) -> Result<apl_runtime::RunOutput, CompileError> {
    let report = run_linked_artifact_report_with_arguments(artifact, input, arguments)?;
    if report.status == LinkedRunStatus::Fail {
        let reason = report
            .output
            .last()
            .cloned()
            .unwrap_or_else(|| "linked artifact failed".to_owned());
        let error = if let Some(code) = report.exit_code {
            apl_runtime::RuntimeError::FailedWithCode {
                message: reason,
                code,
            }
        } else {
            apl_runtime::RuntimeError::Failed(reason)
        };
        return Err(CompileError::Runtime(error));
    }

    Ok(apl_runtime::RunOutput {
        stdout: report.output.concat(),
    })
}

pub fn run_linked_artifact_report(
    artifact: &str,
    input: Vec<String>,
) -> Result<LinkedRunReport, CompileError> {
    run_linked_artifact_report_with_arguments(artifact, input, &[])
}

pub fn run_linked_artifact_report_with_arguments(
    artifact: &str,
    input: Vec<String>,
    arguments: &[String],
) -> Result<LinkedRunReport, CompileError> {
    let arguments = apl_runtime::parse_numbered_input_arguments(arguments).map_err(|message| {
        CompileError::Runtime(apl_runtime::RuntimeError::Message(format!(
            "input argument error: {message}"
        )))
    })?;
    let argument_count = arguments.iter().count() + arguments.iter_named().count();
    let mut bridge_input = Vec::with_capacity(input.len() + argument_count * 2 + 3);
    bridge_input.push(artifact.to_owned());
    bridge_input.push(input.len().to_string());
    bridge_input.extend(input);
    bridge_input.push(argument_count.to_string());
    for (index, value) in arguments.iter() {
        bridge_input.push(index.to_string());
        bridge_input.push(value.to_owned());
    }
    for (name, value) in arguments.iter_named() {
        bridge_input.push(name.to_owned());
        bridge_input.push(value.to_owned());
    }
    let output = run_bootstrap_bridge(LINKED_RUN_BRIDGE, bridge_input)?;
    parse_linked_run_report(&output.stdout)
}

pub fn inspect_linked_artifact(artifact: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(LINKED_MANIFEST_BRIDGE, vec![artifact.to_owned()])?;
    Ok(output.stdout)
}

pub fn lower_linked_artifact_to_native_ir(artifact: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(NATIVE_LOWER_BRIDGE, vec![artifact.to_owned()])?;
    bootstrap_stdout_artifact(output, "low IR artifact")
}

pub fn compile_native_ir_for_source(
    source_path: &Path,
    source: &str,
) -> Result<String, CompileError> {
    let linked = compile_linked_artifact_for_source(source_path, source)?;
    lower_linked_artifact_to_native_ir(&linked)
}

pub fn emit_native_ir_file(source_path: &Path, output_path: &Path) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let artifact = compile_native_ir_for_source(source_path, &source)?;
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn inspect_native_ir(artifact: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(NATIVE_INSPECT_BRIDGE, vec![artifact.to_owned()])?;
    Ok(output.stdout)
}

pub fn lower_native_ir_to_abi(artifact: &str, target: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(
        ABI_LOWER_BRIDGE,
        vec![artifact.to_owned(), target.to_owned()],
    )?;
    bootstrap_stdout_artifact(output, "native ABI artifact")
}

pub fn compile_native_abi_for_source(
    source_path: &Path,
    source: &str,
    target: &str,
) -> Result<String, CompileError> {
    let low_ir = compile_native_ir_for_source(source_path, source)?;
    lower_native_ir_to_abi(&low_ir, target)
}

pub fn emit_native_abi_file(
    source_path: &Path,
    target: &str,
    output_path: &Path,
) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let artifact = compile_native_abi_for_source(source_path, &source, target)?;
    fs::write(output_path, artifact)?;
    Ok(())
}

pub fn inspect_native_abi(artifact: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(ABI_INSPECT_BRIDGE, vec![artifact.to_owned()])?;
    Ok(output.stdout)
}

pub fn emit_assembly_from_native_abi(artifact: &str) -> Result<String, CompileError> {
    let output = run_bootstrap_bridge(ASSEMBLY_EMIT_BRIDGE, vec![artifact.to_owned()])?;
    bootstrap_stdout_artifact(output, "assembly")
}

pub fn compile_assembly_for_source(
    source_path: &Path,
    source: &str,
    target: &str,
) -> Result<String, CompileError> {
    let linked = compile_linked_artifact_for_source(source_path, source)?;
    compile_assembly_for_linked_artifact(&linked, target)
}

pub fn compile_assembly_for_linked_artifact(
    artifact: &str,
    target: &str,
) -> Result<String, CompileError> {
    let low_ir = lower_linked_artifact_to_native_ir(artifact)?;
    let abi = lower_native_ir_to_abi(&low_ir, target)?;
    emit_assembly_from_native_abi(&abi)
}

pub fn emit_assembly_file(
    source_path: &Path,
    target: &str,
    output_path: &Path,
) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let assembly = compile_assembly_for_source(source_path, &source, target)?;
    fs::write(output_path, assembly)?;
    Ok(())
}

pub fn host_native_target() -> Result<&'static str, CompileError> {
    if cfg!(all(target_arch = "x86_64", target_os = "windows")) {
        Ok(WINDOWS_X64_TARGET)
    } else if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        Ok(LINUX_X64_TARGET)
    } else {
        Err(CompileError::Bootstrap(
            "native executable builds currently require x86-64 Windows or Linux".to_owned(),
        ))
    }
}

pub fn build_native_executable_package(
    source_path: &Path,
    output_dir: &Path,
    target: &str,
) -> Result<NativeBuildOutput, CompileError> {
    let source = fs::read_to_string(source_path)?;
    let parsed = apl_parser::parse_program(&source)?;
    if parsed
        .statements
        .iter()
        .any(|statement| matches!(statement, apl_core::Statement::SecretVisibleBlock { .. }))
    {
        return Err(CompileError::Bootstrap(
            "secret red zones require the host runtime backend; use `compile-auto` or `build-host`"
                .to_owned(),
        ));
    }
    let assembly = compile_assembly_for_source(source_path, &source, target)?;

    build_native_package(source_path, output_dir, target, &assembly)
}

pub fn build_native_linked_executable_package(
    artifact_path: &Path,
    output_dir: &Path,
    target: &str,
) -> Result<NativeBuildOutput, CompileError> {
    let artifact = fs::read_to_string(artifact_path)?;
    let assembly = compile_assembly_for_linked_artifact(&artifact, target)?;
    let output = build_native_package(artifact_path, output_dir, target, &assembly)?;
    fs::write(output.package_dir.join("program.apllink"), artifact)?;
    Ok(output)
}

pub fn build_native_bootstrap_compiler_package(
    output_dir: &Path,
    target: &str,
) -> Result<NativeBuildOutput, CompileError> {
    let artifact = compile_bootstrap_compiler_artifact()?;
    let assembly = compile_assembly_for_linked_artifact(&artifact, target)?;
    let identity = Path::new("bootstrap_compiler.apl");
    let output = build_native_package(identity, output_dir, target, &assembly)?;
    fs::write(output.package_dir.join("program.apllink"), artifact)?;
    Ok(output)
}

pub fn build_native_toolchain_package(
    output_dir: &Path,
    target: &str,
) -> Result<NativeBuildOutput, CompileError> {
    let artifact = compile_native_toolchain_artifact()?;
    let assembly = compile_assembly_for_linked_artifact(&artifact, target)?;
    let identity = Path::new("apl_native_toolchain.apl");
    let output = build_native_package(identity, output_dir, target, &assembly)?;
    fs::write(output.package_dir.join("program.apllink"), artifact)?;
    Ok(output)
}

pub fn build_native_executable_with_native_toolchain(
    compiler_executable: &Path,
    source_path: &Path,
    output_dir: &Path,
    target: &str,
) -> Result<NativeBuildOutput, CompileError> {
    let source = fs::read_to_string(source_path)?;
    let libraries = resolve_named_libraries(source_path, &source)?;
    let source = source_with_resolved_library_includes(&source, &libraries)?;
    let assembly = compile_assembly_with_native_toolchain_and_libraries(
        compiler_executable,
        &source,
        target,
        &libraries,
    )?;
    build_native_package(source_path, output_dir, target, &assembly)
}

fn build_native_package(
    identity_path: &Path,
    output_dir: &Path,
    target: &str,
    assembly: &str,
) -> Result<NativeBuildOutput, CompileError> {
    let package_dir = output_dir.to_path_buf();
    let src_dir = package_dir.join("src");
    fs::create_dir_all(&src_dir)?;

    let manifest_path = package_dir.join("Cargo.toml");
    let generated_source_path = src_dir.join("main.rs");
    let assembly_path = package_dir.join("program.s");
    let runtime_root = native_runtime_root(identity_path)?;
    if target == WINDOWS_X64_TARGET {
        stage_windows_resources(identity_path, &package_dir)?;
    }
    let package_name = format!(
        "{}_native",
        compiled_package_name(identity_path.file_stem().and_then(|name| name.to_str()))
    );

    fs::write(
        &manifest_path,
        render_native_manifest(&runtime_root, &package_name),
    )?;
    write_native_cargo_config(&package_dir, &runtime_root)?;
    fs::write(&assembly_path, assembly)?;
    fs::write(&generated_source_path, render_native_main())?;
    if target == WINDOWS_X64_TARGET {
        fs::write(
            package_dir.join("build.rs"),
            render_windows_resource_build_script(),
        )?;
    }

    Ok(NativeBuildOutput {
        package_dir,
        package_name,
        assembly_path,
        manifest_path,
        source_path: generated_source_path,
        target: target.to_owned(),
    })
}

fn stage_windows_resources(
    source_path: &Path,
    package_dir: &Path,
) -> Result<WindowsResourceConfig, CompileError> {
    let config = read_windows_resource_config(source_path)?;
    let resource_dir = package_dir.join("resources");
    fs::create_dir_all(&resource_dir)?;
    let staged = if let Some(icon_path) = config.icon_path.as_ref() {
        let staged_icon = resource_dir.join("app.ico");
        fs::copy(icon_path, &staged_icon)?;
        WindowsResourceConfig {
            icon_path: Some(staged_icon),
        }
    } else {
        config
    };
    fs::write(
        resource_dir.join("app.res"),
        build_windows_resource_file(&staged).map_err(CompileError::Bootstrap)?,
    )?;
    Ok(staged)
}

fn render_windows_resource_build_script() -> &'static str {
    r#"use std::{env, path::PathBuf};

fn main() {
    let resource = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("resources")
        .join("app.res");
    println!("cargo:rerun-if-changed={}", resource.display());
    println!("cargo:rustc-link-arg={}", resource.display());
}
"#
}

fn read_windows_resource_config(source_path: &Path) -> Result<WindowsResourceConfig, CompileError> {
    let config_path = source_path.with_extension("build.toml");
    let source = match fs::read_to_string(&config_path) {
        Ok(source) => source,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(WindowsResourceConfig::default())
        }
        Err(error) => return Err(CompileError::Io(error)),
    };
    let config = source.parse::<toml::Table>().map_err(|error| {
        CompileError::Bootstrap(format!(
            "invalid native build config `{}`: {error}",
            config_path.display()
        ))
    })?;
    if config.get("format").and_then(toml::Value::as_integer) != Some(1) {
        return Err(CompileError::Bootstrap(format!(
            "native build config `{}` must declare `format = 1`",
            config_path.display()
        )));
    }
    let Some(windows) = config.get("windows") else {
        return Ok(WindowsResourceConfig::default());
    };
    let windows = windows.as_table().ok_or_else(|| {
        CompileError::Bootstrap(format!(
            "native build config `{}` must declare `[windows]` as a table",
            config_path.display()
        ))
    })?;
    let Some(icon) = windows.get("icon") else {
        return Ok(WindowsResourceConfig::default());
    };
    let icon = icon
        .as_str()
        .filter(|icon| !icon.is_empty())
        .ok_or_else(|| {
            CompileError::Bootstrap(format!(
                "native build config `{}` requires a nonempty Windows icon path",
                config_path.display()
            ))
        })?;
    let icon_path = PathBuf::from(icon);
    let icon_path = if icon_path.is_absolute() {
        icon_path
    } else {
        source_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(icon_path)
    };
    if !icon_path.is_file() {
        return Err(CompileError::Bootstrap(format!(
            "Windows icon was not found at `{}`",
            icon_path.display()
        )));
    }
    Ok(WindowsResourceConfig {
        icon_path: Some(icon_path),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct IconResources {
    images: Vec<(u16, Vec<u8>)>,
    group: Vec<u8>,
}

const WINDOWS_BUILD_METADATA: &[u8] = br#"{"producer":"APL","message":"Made with APL","format":1}"#;

fn build_windows_resource_file(config: &WindowsResourceConfig) -> Result<Vec<u8>, String> {
    let mut resources = Vec::new();
    write_windows_resource(
        &mut resources,
        ResourceIdentifier::Numeric(0),
        ResourceIdentifier::Numeric(0),
        &[],
    )?;
    write_windows_resource(
        &mut resources,
        ResourceIdentifier::Numeric(10),
        ResourceIdentifier::Text("APL_BUILD_METADATA"),
        WINDOWS_BUILD_METADATA,
    )?;
    if let Some(icon_path) = &config.icon_path {
        let icon = fs::read(icon_path).map_err(|error| {
            format!(
                "could not read Windows icon `{}`: {error}",
                icon_path.display()
            )
        })?;
        let icon = parse_icon_resources(&icon)?;
        for (resource_id, image) in icon.images {
            write_windows_resource(
                &mut resources,
                ResourceIdentifier::Numeric(3),
                ResourceIdentifier::Numeric(resource_id),
                &image,
            )?;
        }
        write_windows_resource(
            &mut resources,
            ResourceIdentifier::Numeric(14),
            ResourceIdentifier::Numeric(1),
            &icon.group,
        )?;
    }
    Ok(resources)
}

#[derive(Clone, Copy)]
enum ResourceIdentifier<'a> {
    Numeric(u16),
    Text(&'a str),
}

fn write_windows_resource(
    output: &mut Vec<u8>,
    resource_type: ResourceIdentifier<'_>,
    name: ResourceIdentifier<'_>,
    data: &[u8],
) -> Result<(), String> {
    let data_size = u32::try_from(data.len()).map_err(|_| "PE resource is too large".to_owned())?;
    let mut header = Vec::new();
    write_resource_identifier(&mut header, resource_type)?;
    write_resource_identifier(&mut header, name)?;
    pad_to_dword(&mut header);
    header.extend_from_slice(&0_u32.to_le_bytes());
    header.extend_from_slice(&0_u16.to_le_bytes());
    header.extend_from_slice(&0_u16.to_le_bytes());
    header.extend_from_slice(&0_u32.to_le_bytes());
    header.extend_from_slice(&0_u32.to_le_bytes());
    let header_size = u32::try_from(8 + header.len())
        .map_err(|_| "PE resource header is too large".to_owned())?;

    output.extend_from_slice(&data_size.to_le_bytes());
    output.extend_from_slice(&header_size.to_le_bytes());
    output.extend_from_slice(&header);
    output.extend_from_slice(data);
    pad_to_dword(output);
    Ok(())
}

fn write_resource_identifier(
    output: &mut Vec<u8>,
    identifier: ResourceIdentifier<'_>,
) -> Result<(), String> {
    match identifier {
        ResourceIdentifier::Numeric(value) => {
            output.extend_from_slice(&0xffff_u16.to_le_bytes());
            output.extend_from_slice(&value.to_le_bytes());
        }
        ResourceIdentifier::Text(value) => {
            if value.contains('\0') {
                return Err("PE resource name must not contain NUL".to_owned());
            }
            for unit in value.encode_utf16().chain(Some(0)) {
                output.extend_from_slice(&unit.to_le_bytes());
            }
        }
    }
    Ok(())
}

fn pad_to_dword(output: &mut Vec<u8>) {
    while output.len() % 4 != 0 {
        output.push(0);
    }
}

fn parse_icon_resources(bytes: &[u8]) -> Result<IconResources, String> {
    if bytes.len() < 6 || read_u16(bytes, 0)? != 0 || read_u16(bytes, 2)? != 1 {
        return Err("Windows icon must start with a valid ICO header".to_owned());
    }
    let count = usize::from(read_u16(bytes, 4)?);
    if count == 0 {
        return Err("Windows icon must contain at least one image".to_owned());
    }
    let directory_end = 6_usize
        .checked_add(
            count
                .checked_mul(16)
                .ok_or_else(|| "ICO directory is too large".to_owned())?,
        )
        .ok_or_else(|| "ICO directory is too large".to_owned())?;
    if directory_end > bytes.len() {
        return Err("Windows icon has a truncated image directory".to_owned());
    }

    let mut group = bytes[..6].to_vec();
    let mut images = Vec::with_capacity(count);
    for index in 0..count {
        let entry = 6 + index * 16;
        let image_size = usize::try_from(read_u32(bytes, entry + 8)?)
            .map_err(|_| "ICO image size does not fit this host".to_owned())?;
        let image_offset = usize::try_from(read_u32(bytes, entry + 12)?)
            .map_err(|_| "ICO image offset does not fit this host".to_owned())?;
        if image_size == 0 {
            return Err(format!("Windows icon image {} is empty", index + 1));
        }
        let image_end = image_offset
            .checked_add(image_size)
            .ok_or_else(|| format!("Windows icon image {} range overflows", index + 1))?;
        let image = bytes
            .get(image_offset..image_end)
            .ok_or_else(|| format!("Windows icon image {} extends beyond the file", index + 1))?;
        let resource_id = u16::try_from(index + 1)
            .map_err(|_| "Windows icon contains too many images".to_owned())?;
        group.extend_from_slice(&bytes[entry..entry + 12]);
        group.extend_from_slice(&resource_id.to_le_bytes());
        images.push((resource_id, image.to_vec()));
    }
    Ok(IconResources { images, group })
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let value = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| "Windows icon is truncated".to_owned())?;
    Ok(u16::from_le_bytes([value[0], value[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let value = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "Windows icon is truncated".to_owned())?;
    Ok(u32::from_le_bytes([value[0], value[1], value[2], value[3]]))
}

pub fn build_executable_package(
    source_path: &Path,
    output_dir: &Path,
    runtime_prelude: &str,
) -> Result<BuildOutput, CompileError> {
    let source = fs::read_to_string(source_path)?;
    let parsed = apl_parser::parse_program(&source)?;
    let program = if parsed.statements.iter().any(|statement| matches!(statement, apl_core::Statement::ThreadDecl(_))) {
        prepare_thread_program_for_source(source_path, &source)?
    } else {
        checked_program_with_prelude(runtime_prelude, &source)?
    };
    let ir = apl_ir::encode_program(&program)?;

    let package_dir = output_dir.to_path_buf();
    let src_dir = package_dir.join("src");
    fs::create_dir_all(&src_dir)?;

    let manifest_path = package_dir.join("Cargo.toml");
    let generated_source_path = src_dir.join("main.rs");
    let ir_path = package_dir.join("program.aplc");
    let workspace_root = workspace_root_from_source(source_path);

    let package_name =
        compiled_package_name(source_path.file_stem().and_then(|name| name.to_str()));

    fs::write(
        &manifest_path,
        render_manifest(&workspace_root, &package_name),
    )?;
    fs::write(&ir_path, &ir)?;
    fs::write(&generated_source_path, render_main(&ir))?;
    if let Ok(runtime_root) = native_runtime_root(source_path) {
        write_native_cargo_config(&package_dir, &runtime_root)?;
    }

    Ok(BuildOutput {
        package_dir,
        package_name,
        ir_path,
        manifest_path,
        source_path: generated_source_path,
    })
}

pub fn build_linked_executable_package(
    source_path: &Path,
    output_dir: &Path,
) -> Result<LinkedBuildOutput, CompileError> {
    let source = fs::read_to_string(source_path)?;
    let artifact = compile_linked_artifact_for_source(source_path, &source)?;

    let package_dir = output_dir.to_path_buf();
    let src_dir = package_dir.join("src");
    fs::create_dir_all(&src_dir)?;

    let manifest_path = package_dir.join("Cargo.toml");
    let generated_source_path = src_dir.join("main.rs");
    let artifact_path = package_dir.join("program.apllink");
    let workspace_root = workspace_root_from_source(source_path);
    let package_name =
        compiled_package_name(source_path.file_stem().and_then(|name| name.to_str()));

    fs::write(
        &manifest_path,
        render_linked_manifest(&workspace_root, &package_name),
    )?;
    fs::write(&artifact_path, artifact)?;
    fs::write(&generated_source_path, render_linked_main())?;

    Ok(LinkedBuildOutput {
        package_dir,
        package_name,
        artifact_path,
        manifest_path,
        source_path: generated_source_path,
    })
}

pub fn emit_ir_file(
    source_path: &Path,
    output_path: &Path,
    runtime_prelude: &str,
) -> Result<(), CompileError> {
    let source = fs::read_to_string(source_path)?;
    let parsed = apl_parser::parse_program(&source)?;
    let program = if parsed.statements.iter().any(|statement| matches!(statement, apl_core::Statement::ThreadDecl(_))) {
        prepare_thread_program_for_source(source_path, &source)?
    } else {
        checked_program_with_prelude(runtime_prelude, &source)?
    };
    let ir = apl_ir::encode_program(&program)?;
    fs::write(output_path, ir)?;
    Ok(())
}

pub fn compose_program(runtime_prelude: &str, source: &str) -> String {
    let mut combined = String::new();
    combined.push_str(runtime_prelude.trim());
    combined.push_str("\n\n");
    combined.push_str(source.trim());
    combined.push('\n');
    combined
}

pub fn checked_program_with_prelude(
    runtime_prelude: &str,
    source: &str,
) -> Result<apl_core::Program, CompileError> {
    let prelude = apl_parser::parse_program(runtime_prelude)?;
    let program = apl_parser::parse_program(source)?;
    apl_core::validate_program_with_prelude(&prelude, &program)?;

    let mut statements = prelude.statements;
    statements.extend(program.statements);
    Ok(apl_core::Program::new(statements))
}

fn run_bootstrap_bridge(
    bridge_source: &str,
    input: Vec<String>,
) -> Result<apl_runtime::RunOutput, CompileError> {
    let source = compose_program(STANDARD_PRELUDE, bridge_source);
    thread::Builder::new()
        .name("apl-bootstrap-compiler".to_owned())
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let program = apl_parser::parse_program(&source)?;
            apl_core::validate_program(&program)?;
            Ok(apl_runtime::run_program(&program, input)?)
        })?
        .join()
        .map_err(|_| CompileError::Bootstrap("APL compiler bridge panicked".to_owned()))?
}

fn bootstrap_stdout_artifact(
    output: apl_runtime::RunOutput,
    artifact_name: &str,
) -> Result<String, CompileError> {
    if output.stdout.is_empty() {
        Err(CompileError::Bootstrap(format!(
            "APL compiler returned no {artifact_name}"
        )))
    } else {
        Ok(output.stdout)
    }
}

fn render_bootstrap_compiler_driver(runtime_module: &str) -> String {
    let runtime_module = apl_string_literal(runtime_module);
    format!(
        r#"func anys VTime aplcompiler.emit_report(anys VTime status, anys VTime payload) {{
  out "{BOOTSTRAP_COMPILER_PROTOCOL}"
  out status
  out ":"
  out len(payload)
  out ":"
  out payload
  stop
}}

AVStr aplcompiler.runtime_module = {runtime_module}
AVStr aplcompiler.first_input = input
VTime aplcompiler.report = NONE

if aplcompiler.first_input == "{BOOTSTRAP_COMPILER_LIBRARY_REQUEST}" {{
  VTime aplcompiler.library_count = int(input)
  VTime aplcompiler.libraries = []
  VTime aplcompiler.library_index = 0

  while (aplcompiler.library_index < aplcompiler.library_count) (-1) {{
    VTime aplcompiler.library_name = input
    VTime aplcompiler.library_artifact = input
    add(aplcompiler.libraries, [aplcompiler.library_name, aplcompiler.library_artifact])
    aplcompiler.library_index += 1
  }}

  VTime aplcompiler.source = input
  aplcompiler.report = bootstrap.linked_artifact_with_module_and_libraries_report(aplcompiler.runtime_module, aplcompiler.libraries, aplcompiler.source)
}} else {{
  aplcompiler.report = bootstrap.linked_artifact_with_module_report(aplcompiler.runtime_module, aplcompiler.first_input)
}}

if get(aplcompiler.report, 0) != vm.FLOW_OK {{
  VTime aplcompiler.error_emitted = aplcompiler.emit_report(vm.FLOW_FAIL, get(aplcompiler.report, 1))
}}

VTime aplcompiler.artifact_emitted = aplcompiler.emit_report(vm.FLOW_OK, get(aplcompiler.report, 1))"#
    )
}

fn render_native_toolchain_driver(runtime_module: &str) -> String {
    let runtime_module = apl_string_literal(runtime_module);
    format!(
        r#"func anys VTime aplnative.emit_report(anys VTime status, anys VTime payload) {{
  out "{NATIVE_COMPILER_PROTOCOL}"
  out status
  out ":"
  out len(payload)
  out ":"
  out payload
  stop
}}

AVStr aplnative.runtime_module = {runtime_module}
AVStr aplnative.request = input

if aplnative.request != "{NATIVE_COMPILER_REQUEST}" {{
  VTime aplnative.bad_request = aplnative.emit_report(vm.FLOW_FAIL, "invalid native compiler request")
}}

AVStr aplnative.target = input
VTime aplnative.library_count = int(input)
VTime aplnative.libraries = []
VTime aplnative.library_index = 0

while (aplnative.library_index < aplnative.library_count) (-1) {{
  VTime aplnative.library_name = input
  VTime aplnative.library_artifact = input
  add(aplnative.libraries, [aplnative.library_name, aplnative.library_artifact])
  aplnative.library_index += 1
}}

VTime aplnative.source = input
VTime aplnative.linked = bootstrap.linked_artifact_with_module_and_libraries_report(aplnative.runtime_module, aplnative.libraries, aplnative.source)

if get(aplnative.linked, 0) != vm.FLOW_OK {{
  VTime aplnative.link_error = aplnative.emit_report(vm.FLOW_FAIL, get(aplnative.linked, 1))
}}

VTime aplnative.low = native.lower_linked_artifact_report(get(aplnative.linked, 1))

if get(aplnative.low, 0) != vm.FLOW_OK {{
  VTime aplnative.low_error = aplnative.emit_report(vm.FLOW_FAIL, get(aplnative.low, 1))
}}

VTime aplnative.abi = abi.lower_encoded_report(get(aplnative.low, 1), aplnative.target)

if get(aplnative.abi, 0) != vm.FLOW_OK {{
  VTime aplnative.abi_error = aplnative.emit_report(vm.FLOW_FAIL, get(aplnative.abi, 1))
}}

VTime aplnative.assembly = assembly.emit_encoded_report(get(aplnative.abi, 1))

if get(aplnative.assembly, 0) != vm.FLOW_OK {{
  VTime aplnative.assembly_error = aplnative.emit_report(vm.FLOW_FAIL, get(aplnative.assembly, 1))
}}

VTime aplnative.emitted = aplnative.emit_report(vm.FLOW_OK, get(aplnative.assembly, 1))"#
    )
}

fn bootstrap_compiler_input(source: &str, libraries: &[NamedLibrary]) -> Vec<String> {
    if libraries.is_empty() {
        return vec![source.to_owned()];
    }

    let mut input = Vec::with_capacity(libraries.len() * 2 + 3);
    input.push(BOOTSTRAP_COMPILER_LIBRARY_REQUEST.to_owned());
    input.push(libraries.len().to_string());
    for library in libraries {
        input.push(library.name.clone());
        input.push(library.artifact.clone());
    }
    input.push(source.to_owned());
    input
}

fn native_compiler_input(source: &str, target: &str, libraries: &[NamedLibrary]) -> Vec<String> {
    let mut input = Vec::with_capacity(libraries.len() * 2 + 4);
    input.push(NATIVE_COMPILER_REQUEST.to_owned());
    input.push(target.to_owned());
    input.push(libraries.len().to_string());
    for library in libraries {
        input.push(library.name.clone());
        input.push(library.artifact.clone());
    }
    input.push(source.to_owned());
    input
}

fn encode_native_input(values: &[String]) -> Vec<u8> {
    let payload_len = values.iter().map(String::len).sum::<usize>();
    let mut encoded = Vec::with_capacity(NATIVE_INPUT_PROTOCOL.len() + payload_len + 32);
    encoded.extend_from_slice(NATIVE_INPUT_PROTOCOL);
    encoded.extend_from_slice(values.len().to_string().as_bytes());
    encoded.push(b':');
    for value in values {
        encoded.extend_from_slice(value.len().to_string().as_bytes());
        encoded.push(b':');
        encoded.extend_from_slice(value.as_bytes());
    }
    encoded
}

fn apl_string_literal(value: &str) -> String {
    let mut literal = String::with_capacity(value.len() + 2);
    literal.push('"');
    for ch in value.chars() {
        match ch {
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            '\0' => literal.push_str("\\0"),
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            _ => literal.push(ch),
        }
    }
    literal.push('"');
    literal
}

fn parse_bootstrap_compiler_output(output: &str) -> Result<String, CompileError> {
    if let Some(mut response) = output.strip_prefix(BOOTSTRAP_COMPILER_PROTOCOL) {
        let Some(status) = take_protocol_field(&mut response) else {
            return Err(invalid_bootstrap_compiler_response());
        };
        let Some(char_count) = take_protocol_usize(&mut response) else {
            return Err(invalid_bootstrap_compiler_response());
        };
        let Some(payload) = take_protocol_chars(&mut response, char_count) else {
            return Err(invalid_bootstrap_compiler_response());
        };

        if !response.is_empty() {
            return Err(invalid_bootstrap_compiler_response());
        }

        return match status {
            "OK" if is_linked_artifact(payload) => Ok(payload.to_owned()),
            "OK" => Err(CompileError::Bootstrap(
                "APL bootstrap compiler returned an invalid linked artifact".to_owned(),
            )),
            "FAIL" => Err(CompileError::Bootstrap(if payload.is_empty() {
                "APL bootstrap compiler failed without a diagnostic".to_owned()
            } else {
                payload.to_owned()
            })),
            _ => Err(invalid_bootstrap_compiler_response()),
        };
    }

    if let Some(artifact) = output.strip_prefix(LEGACY_BOOTSTRAP_COMPILER_OK) {
        if is_linked_artifact(artifact) {
            return Ok(artifact.to_owned());
        }
        return Err(CompileError::Bootstrap(
            "APL bootstrap compiler returned an invalid linked artifact".to_owned(),
        ));
    }

    if let Some(message) = output.strip_prefix(LEGACY_BOOTSTRAP_COMPILER_ERROR) {
        return Err(CompileError::Bootstrap(if message.is_empty() {
            "APL bootstrap compiler failed without a diagnostic".to_owned()
        } else {
            message.to_owned()
        }));
    }

    Err(invalid_bootstrap_compiler_response())
}

fn parse_native_compiler_output(output: &str) -> Result<String, CompileError> {
    let Some(mut response) = output.strip_prefix(NATIVE_COMPILER_PROTOCOL) else {
        return Err(invalid_native_compiler_response());
    };
    let Some(status) = take_protocol_field(&mut response) else {
        return Err(invalid_native_compiler_response());
    };
    let Some(char_count) = take_protocol_usize(&mut response) else {
        return Err(invalid_native_compiler_response());
    };
    let Some(payload) = take_protocol_chars(&mut response, char_count) else {
        return Err(invalid_native_compiler_response());
    };
    if !response.is_empty() {
        return Err(invalid_native_compiler_response());
    }

    match status {
        "OK" if payload.starts_with("# APLASM1 runtime-abi=1 target=") => Ok(payload.to_owned()),
        "OK" => Err(CompileError::Bootstrap(
            "native APL compiler returned invalid assembly".to_owned(),
        )),
        "FAIL" => Err(CompileError::Bootstrap(if payload.is_empty() {
            "native APL compiler failed without a diagnostic".to_owned()
        } else {
            payload.to_owned()
        })),
        _ => Err(invalid_native_compiler_response()),
    }
}

fn invalid_bootstrap_compiler_response() -> CompileError {
    CompileError::Bootstrap("APL bootstrap compiler returned an invalid response".to_owned())
}

fn invalid_native_compiler_response() -> CompileError {
    CompileError::Bootstrap("native APL compiler returned an invalid response".to_owned())
}

fn is_linked_artifact(value: &str) -> bool {
    value.starts_with(LINKED_ARTIFACT_PROTOCOL)
        || value.starts_with(LEGACY_LINKED_ARTIFACT_PROTOCOL)
}

fn parse_linked_run_report(output: &str) -> Result<LinkedRunReport, CompileError> {
    let Some(mut payload) = output.strip_prefix(LINKED_RUN_PROTOCOL) else {
        return Err(invalid_linked_run_response());
    };
    let status = match take_protocol_field(&mut payload) {
        Some("OK") => LinkedRunStatus::Ok,
        Some("STOP") => LinkedRunStatus::Stop,
        Some("FAIL") => LinkedRunStatus::Fail,
        _ => return Err(invalid_linked_run_response()),
    };
    let exit_code = match take_protocol_field(&mut payload) {
        Some("") => None,
        Some(value) => Some(
            value
                .parse::<i32>()
                .map_err(|_| invalid_linked_run_response())?,
        ),
        None => return Err(invalid_linked_run_response()),
    };
    let Some(output_count) = take_protocol_usize(&mut payload) else {
        return Err(invalid_linked_run_response());
    };
    let mut values = Vec::with_capacity(output_count);

    for _ in 0..output_count {
        let Some(char_count) = take_protocol_usize(&mut payload) else {
            return Err(invalid_linked_run_response());
        };
        let Some(value) = take_protocol_chars(&mut payload, char_count) else {
            return Err(invalid_linked_run_response());
        };
        values.push(value.to_owned());
    }

    if !payload.is_empty() {
        return Err(invalid_linked_run_response());
    }

    Ok(LinkedRunReport {
        status,
        output: values,
        exit_code,
    })
}

fn take_protocol_field<'a>(payload: &mut &'a str) -> Option<&'a str> {
    let end = payload.find(':')?;
    let field = &payload[..end];
    *payload = &payload[end + 1..];
    Some(field)
}

fn take_protocol_usize(payload: &mut &str) -> Option<usize> {
    take_protocol_field(payload)?.parse().ok()
}

fn take_protocol_chars<'a>(payload: &mut &'a str, count: usize) -> Option<&'a str> {
    let mut byte_end = 0;
    let mut chars = payload.char_indices();
    for _ in 0..count {
        let (offset, ch) = chars.next()?;
        byte_end = offset + ch.len_utf8();
    }
    let value = &payload[..byte_end];
    *payload = &payload[byte_end..];
    Some(value)
}

fn invalid_linked_run_response() -> CompileError {
    CompileError::Bootstrap("invalid APL linked run response".to_owned())
}

fn parse_library_discovery_output(output: &str) -> Result<Vec<String>, CompileError> {
    let Some(mut payload) = output.strip_prefix(LIBRARY_DISCOVERY_PROTOCOL) else {
        return Err(invalid_library_discovery_response());
    };
    let Some(status) = take_protocol_field(&mut payload) else {
        return Err(invalid_library_discovery_response());
    };
    let Some(value_count) = take_protocol_usize(&mut payload) else {
        return Err(invalid_library_discovery_response());
    };
    let mut values = Vec::with_capacity(value_count);

    for _ in 0..value_count {
        let Some(char_count) = take_protocol_usize(&mut payload) else {
            return Err(invalid_library_discovery_response());
        };
        let Some(value) = take_protocol_chars(&mut payload, char_count) else {
            return Err(invalid_library_discovery_response());
        };
        values.push(value.to_owned());
    }

    if !payload.is_empty() {
        return Err(invalid_library_discovery_response());
    }

    match status {
        "OK" => Ok(values),
        "FAIL" if values.len() == 1 => Err(CompileError::Bootstrap(values.remove(0))),
        _ => Err(invalid_library_discovery_response()),
    }
}

fn invalid_library_discovery_response() -> CompileError {
    CompileError::Bootstrap("invalid APL library discovery response".to_owned())
}

const LINKED_COMPILE_BRIDGE: &str = r#"VTime aplhost.runtime_source = input
VTime aplhost.program_source = input
VTime aplhost.compile_report = bootstrap.linked_artifact_with_libraries_report(aplhost.runtime_source, [], aplhost.program_source)
if get(aplhost.compile_report, 0) != vm.FLOW_OK {
  fail get(aplhost.compile_report, 1)
}
out get(aplhost.compile_report, 1)"#;

const MODULE_COMPILE_BRIDGE: &str = r#"VTime aplhost.source = input
VTime aplhost.module_report = bootstrap.module_report(aplhost.source)
if get(aplhost.module_report, 0) != vm.FLOW_OK {
  fail get(aplhost.module_report, 1)
}
out get(aplhost.module_report, 1)"#;

const DEPENDENT_MODULE_COMPILE_BRIDGE: &str = r#"VTime aplhost.library_count = int(input)
VTime aplhost.libraries = []
VTime aplhost.library_index = 0
while (aplhost.library_index < aplhost.library_count) (-1) {
  VTime aplhost.library_name = input
  VTime aplhost.library_artifact = input
  add(aplhost.libraries, [aplhost.library_name, aplhost.library_artifact])
  aplhost.library_index += 1
}
VTime aplhost.source = input
VTime aplhost.module_report = bootstrap.dependent_module_report(aplhost.libraries, aplhost.source)
if get(aplhost.module_report, 0) != vm.FLOW_OK {
  fail get(aplhost.module_report, 1)
}
out get(aplhost.module_report, 1)"#;

const MODULE_EXTEND_BRIDGE: &str = r#"VTime aplhost.module = input
VTime aplhost.source = input
VTime aplhost.module_report = bootstrap.extend_module_report(aplhost.module, aplhost.source)
if get(aplhost.module_report, 0) != vm.FLOW_OK {
  fail get(aplhost.module_report, 1)
}
out get(aplhost.module_report, 1)"#;

const MODULE_SOURCES_COMPILE_BRIDGE: &str = r#"VTime aplhost.source_count = int(input)
VTime aplhost.sources = []
VTime aplhost.source_index = 0
while (aplhost.source_index < aplhost.source_count) (-1) {
  add(aplhost.sources, input)
  aplhost.source_index += 1
}
VTime aplhost.module_report = bootstrap.modules_report(aplhost.sources)
if get(aplhost.module_report, 0) != vm.FLOW_OK {
  fail get(aplhost.module_report, 1)
}
out get(aplhost.module_report, 1)"#;

const LINKED_MODULE_COMPILE_BRIDGE: &str = r#"VTime aplhost.module = input
VTime aplhost.source = input
VTime aplhost.compile_report = bootstrap.linked_artifact_with_module_report(aplhost.module, aplhost.source)
if get(aplhost.compile_report, 0) != vm.FLOW_OK {
  fail get(aplhost.compile_report, 1)
}
out get(aplhost.compile_report, 1)"#;

const LINKED_LIBRARIES_COMPILE_BRIDGE: &str = r#"VTime aplhost.base_source = input
VTime aplhost.library_count = int(input)
VTime aplhost.libraries = []
VTime aplhost.library_index = 0
while (aplhost.library_index < aplhost.library_count) (-1) {
  VTime aplhost.library_name = input
  VTime aplhost.library_artifact = input
  add(aplhost.libraries, [aplhost.library_name, aplhost.library_artifact])
  aplhost.library_index += 1
}
VTime aplhost.source = input
VTime aplhost.compile_report = bootstrap.linked_artifact_with_libraries_report(aplhost.base_source, aplhost.libraries, aplhost.source)
if get(aplhost.compile_report, 0) != vm.FLOW_OK {
  fail get(aplhost.compile_report, 1)
}
out get(aplhost.compile_report, 1)"#;

const LINKED_RUN_BRIDGE: &str = r#"func anys VTime aplhost.emit_run_report(anys VTime status, anys VTime code, anys VTime output) {
  out "APLRUN2:"
  out status
  out ":"
  if code != NONE {
    out code
  }
  out ":"
  out len(output)
  out ":"

  pick(output): aplhost.item {
    out len(aplhost.item)
    out ":"
    out aplhost.item
  }

  stop
}

VTime aplhost.encoded = input
VTime aplhost.loaded_report = bootstrap.load_linked_artifact_report(aplhost.encoded)

if get(aplhost.loaded_report, 0) != vm.FLOW_OK {
  VTime aplhost.invalid_emitted = aplhost.emit_run_report(vm.FLOW_FAIL, NONE, [get(aplhost.loaded_report, 1)])
}

VTime aplhost.inputs = []
VTime aplhost.input_count = int(input)
VTime aplhost.input_index = 0

while (aplhost.input_index < aplhost.input_count) (-1) {
  add(aplhost.inputs, input)
  aplhost.input_index += 1
}

VTime aplhost.input_arguments = []
VTime aplhost.argument_count = int(input)
VTime aplhost.argument_index = 0

while (aplhost.argument_index < aplhost.argument_count) (-1) {
  VTime aplhost.slot_text = input
  VTime aplhost.slot = int(aplhost.slot_text)
  if aplhost.slot == NONE {
    aplhost.slot = aplhost.slot_text
  }
  VTime aplhost.value = input
  add(aplhost.input_arguments, [aplhost.slot, aplhost.value])
  aplhost.argument_index += 1
}

VTime aplhost.run_report = bootstrap.run_loaded_image_with_bound_input_report(get(aplhost.loaded_report, 1), aplhost.inputs, aplhost.input_arguments)
VTime aplhost.output = get(aplhost.run_report, 1)
VTime aplhost.status = get(aplhost.run_report, 0)
VTime aplhost.code = NONE
if aplhost.status[0:4] == "ERR:" {
  aplhost.code = int(aplhost.status[4:])
  aplhost.status = vm.FLOW_FAIL
}
VTime aplhost.report_emitted = aplhost.emit_run_report(aplhost.status, aplhost.code, aplhost.output)"#;

const LINKED_MANIFEST_BRIDGE: &str = r#"VTime aplhost.encoded = input
VTime aplhost.manifest_report = bootstrap.linked_artifact_manifest_report(aplhost.encoded)

if get(aplhost.manifest_report, 0) != vm.FLOW_OK {
  fail get(aplhost.manifest_report, 1)
}

VTime aplhost.manifest = get(aplhost.manifest_report, 1)

if aplhost.manifest == NONE {
  out "manifest unavailable (legacy APLLINK2)\n"
} else {
  out "manifest "
  out get(aplhost.manifest, 0)
  out "\n"

  pick(get(aplhost.manifest, 1)): aplhost.library {
    out get(aplhost.library, 0)
    out "\n"

    pick(get(aplhost.library, 1)): aplhost.exclusion {
      out "  exclude "
      out aplhost.exclusion
      out "\n"
    }
  }
}"#;

const NATIVE_LOWER_BRIDGE: &str = r#"VTime aplhost.encoded = input
VTime aplhost.lowered = native.lower_linked_artifact_report(aplhost.encoded)

if get(aplhost.lowered, 0) != vm.FLOW_OK {
  fail get(aplhost.lowered, 1)
}

out get(aplhost.lowered, 1)"#;

const NATIVE_INSPECT_BRIDGE: &str = r#"VTime aplhost.encoded = input
VTime aplhost.description = native.describe_image_report(aplhost.encoded)

if get(aplhost.description, 0) != vm.FLOW_OK {
  fail get(aplhost.description, 1)
}

out get(aplhost.description, 1)"#;

const ABI_LOWER_BRIDGE: &str = r#"VTime aplhost.encoded = input
VTime aplhost.target = input
VTime aplhost.lowered = abi.lower_encoded_report(aplhost.encoded, aplhost.target)

if get(aplhost.lowered, 0) != vm.FLOW_OK {
  fail get(aplhost.lowered, 1)
}

out get(aplhost.lowered, 1)"#;

const ABI_INSPECT_BRIDGE: &str = r#"VTime aplhost.encoded = input
VTime aplhost.description = abi.describe_image_report(aplhost.encoded)

if get(aplhost.description, 0) != vm.FLOW_OK {
  fail get(aplhost.description, 1)
}

out get(aplhost.description, 1)"#;

const ASSEMBLY_EMIT_BRIDGE: &str = r#"VTime aplhost.encoded = input
VTime aplhost.emitted = assembly.emit_encoded_report(aplhost.encoded)

if get(aplhost.emitted, 0) != vm.FLOW_OK {
  fail get(aplhost.emitted, 1)
}

out get(aplhost.emitted, 1)"#;

const LIBRARY_DISCOVERY_BRIDGE: &str = r#"func anys VTime aplhost.emit_library_report(anys VTime status, anys VTime values) {
  out "APLLIB1:"
  out status
  out ":"
  out len(values)
  out ":"

  pick(values): aplhost.value {
    out len(aplhost.value)
    out ":"
    out aplhost.value
  }

  stop
}

VTime aplhost.report = bootstrap.requested_libraries_report(input)

if get(aplhost.report, 0) != vm.FLOW_OK {
  VTime aplhost.failure_emitted = aplhost.emit_library_report(vm.FLOW_FAIL, [get(aplhost.report, 1)])
}

VTime aplhost.success_emitted = aplhost.emit_library_report(vm.FLOW_OK, get(aplhost.report, 1))"#;

fn compiled_package_name(source_stem: Option<&str>) -> String {
    let name = source_stem
        .map(sanitize_package_name)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "apl_program".to_owned());
    format!("{name}_compiled")
}

fn render_manifest(workspace_root: &Path, package_name: &str) -> String {
    let core_path = toml_path(&workspace_root.join("crates/apl_core"));
    let runtime_path = toml_path(&workspace_root.join("crates/apl_runtime"));

    format!(
        r#"[package]
name = "{package_name}"
version = "0.1.0"
edition = "2021"

[workspace]

[dependencies]
apl_core = {{ path = "{core_path}" }}
apl_runtime = {{ path = "{runtime_path}" }}
"#
    )
}

fn render_linked_manifest(workspace_root: &Path, package_name: &str) -> String {
    let compiler_path = toml_path(&workspace_root.join("crates/apl_compiler"));

    format!(
        r#"[package]
name = "{package_name}"
version = "0.1.0"
edition = "2021"

[workspace]

[dependencies]
apl_compiler = {{ path = "{compiler_path}" }}
"#
    )
}

fn render_native_manifest(runtime_root: &Path, package_name: &str) -> String {
    let runtime_path = toml_path(runtime_root);

    format!(
        r#"[package]
name = "{package_name}"
version = "0.1.0"
edition = "2021"

[workspace]

[dependencies]
apl_native_runtime = {{ path = "{runtime_path}" }}
"#
    )
}

fn write_native_cargo_config(package_dir: &Path, runtime_root: &Path) -> Result<(), CompileError> {
    let vendor = runtime_root.join("vendor");
    let cargo_dir = package_dir.join(".cargo");
    fs::create_dir_all(&cargo_dir)?;
    let mut config = String::new();
    if vendor.is_dir() {
        config.push_str(&format!(
            r#"[net]
offline = true

[source.crates-io]
replace-with = "apl-vendored-sources"

[source.apl-vendored-sources]
directory = "{}"

"#,
            toml_path(&vendor)
        ));
    }
    // The generated APL assembly stores absolute pointers in its read-only
    // tables.  A non-PIE Linux executable is the correct ABI for this first
    // native target and avoids text-relocation failures for larger programs.
    config.push_str(
        r#"[target.x86_64-unknown-linux-gnu]
rustflags = ["-C", "link-arg=-no-pie"]
"#,
    );
    fs::write(
        cargo_dir.join("config.toml"),
        config,
    )?;
    Ok(())
}

fn render_native_main() -> String {
    r#"#![allow(bad_asm_style)]

use std::{arch::global_asm, ffi::c_void, process};

use apl_native_runtime::NativeContext;

global_asm!(include_str!("../program.s"));

extern "C" {
    fn apl_program_entry(context: *mut c_void) -> i32;
}

fn main() {
    let mut context = NativeContext::from_process().unwrap_or_else(|error| {
        eprintln!("APL input error: {error}");
        process::exit(1);
    });
    let status = unsafe { apl_program_entry((&mut context as *mut NativeContext).cast()) };
    process::exit(status);
}
"#
    .to_owned()
}

fn render_main(ir: &[u8]) -> String {
    format!(
        r#"use std::{{env, io::{{IsTerminal, Read, Write}}, process}};

fn read_input() -> Vec<String> {{
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {{
        return Vec::new();
    }}

    let mut input = String::new();
    let _ = stdin.read_to_string(&mut input);
    input.lines().map(str::to_owned).collect()
}}

fn main() {{
    let _brand = std::hint::black_box("APLBUILD1:Made with APL");
    let input = read_input();
    let arguments = env::args().skip(1).collect::<Vec<_>>();

    match apl_runtime::run_ir_bytes_report_with_arguments(COMPILED_APL_IR, input, &arguments) {{
        Ok(apl_runtime::IrRunReport::Ordinary(output)) => print!("{{}}", output.stdout),
        Ok(apl_runtime::IrRunReport::Threaded(report)) => {{
            print!("{{}}", report.output.stdout);
            if let Err(error) = std::io::stdout().flush() {{
                eprintln!("APL output error: {{error}}");
                process::exit(1);
            }}
            for error in &report.errors {{
                eprintln!("APL train error: {{error}}");
            }}
            if !report.parked.is_empty() {{
                let waits = report.parked.iter()
                    .map(|(train, station)| format!("`{{train}}` waits for `{{station}}`"))
                    .collect::<Vec<_>>().join(", ");
                eprintln!("APL parked trains: {{waits}}");
            }}
            if !report.errors.is_empty() || !report.parked.is_empty() {{
                process::exit(1);
            }}
        }}
        Err(apl_runtime::RuntimeError::Failed(message)) => {{
            eprintln!("APL fail: {{message}}");
            process::exit(1);
        }}
        Err(apl_runtime::RuntimeError::FailedWithCode {{ message, code }}) => {{
            eprintln!("{{message}}");
            process::exit(code);
        }}
        Err(error) => {{
            eprintln!("APL runtime error: {{error:?}}");
            process::exit(1);
        }}
    }}
}}

const COMPILED_APL_IR: &[u8] = &[
{}
];
"#,
        render_byte_array(ir)
    )
}

fn render_linked_main() -> String {
    r#"use std::{env, io::{IsTerminal, Read}, process};

fn read_input() -> Vec<String> {
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Vec::new();
    }

    let mut input = String::new();
    let _ = stdin.read_to_string(&mut input);
    input.lines().map(str::to_owned).collect()
}

fn main() {
    let input = read_input();
    let arguments = env::args().skip(1).collect::<Vec<_>>();

    match apl_compiler::run_linked_artifact_with_arguments(APL_LINKED_ARTIFACT, input, &arguments) {
        Ok(output) => print!("{}", output.stdout),
        Err(error) => {
            eprintln!("APL linked artifact error: {error:?}");
            process::exit(1);
        }
    }
}

const APL_LINKED_ARTIFACT: &str = include_str!("../program.apllink");
"#
    .to_owned()
}

fn render_byte_array(bytes: &[u8]) -> String {
    bytes
        .chunks(16)
        .map(|chunk| {
            let values = chunk
                .iter()
                .map(|byte| format!("0x{byte:02x}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("    {values},")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn workspace_root_from_source(source_path: &Path) -> PathBuf {
    let find_workspace = |path: &Path| {
        path.ancestors()
            .find(|ancestor| ancestor.join("crates/apl_runtime").exists())
            .map(Path::to_path_buf)
    };
    std::env::current_exe()
        .ok()
        .and_then(|path| find_workspace(&path))
        .or_else(|| {
            source_path
                .canonicalize()
                .ok()
                .and_then(|path| find_workspace(&path))
        })
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .and_then(|path| find_workspace(&path))
        })
        .or_else(|| {
            // Tests and isolated developer builds may place the executable
            // outside the workspace and compile a source file from a temp
            // directory. Keep the compiler usable in that layout without
            // changing the portable-package rule above: an installed
            // executable with its own `crates/` directory is still selected
            // first, while this fallback points at the workspace that built
            // the compiler.
            find_workspace(Path::new(env!("CARGO_MANIFEST_DIR")))
        })
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn native_runtime_root(source_path: &Path) -> Result<PathBuf, CompileError> {
    let is_runtime =
        |path: &Path| path.join("Cargo.toml").is_file() && path.join("src/lib.rs").is_file();

    if let Some(path) = env::current_exe()
        .ok()
        .and_then(|path| {
            path.parent()
                .map(|parent| parent.join("compiler/native-runtime"))
        })
        .filter(|path| is_runtime(path))
    {
        return Ok(path);
    }

    if let Some(path) = env::var_os("APL_NATIVE_RUNTIME_DIR").map(PathBuf::from) {
        if is_runtime(&path) {
            return Ok(path);
        }
        return Err(CompileError::Bootstrap(format!(
            "APL_NATIVE_RUNTIME_DIR does not contain an APL native runtime: {}",
            path.display()
        )));
    }

    // Development binaries live under target/{debug,release}. Their source
    // tree is independent of the APL program's current working directory.
    if let Some(path) = env::current_exe().ok().and_then(|exe| {
        exe.ancestors()
            .map(|ancestor| ancestor.join("crates/apl_native_runtime"))
            .find(|candidate| is_runtime(candidate))
    }) {
        return Ok(path);
    }

    let workspace = workspace_root_from_source(source_path);
    let path = workspace.join("crates/apl_native_runtime");
    if is_runtime(&path) {
        return Ok(path);
    }

    Err(CompileError::Bootstrap(
        "APL native runtime was not found; reinstall APL or set APL_NATIVE_RUNTIME_DIR".to_owned(),
    ))
}

fn toml_path(path: &Path) -> String {
    path.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
}

fn sanitize_package_name(raw: &str) -> String {
    raw.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_compiler_accepts_namespace_call_inside_slice() {
        let source = "AVInt std::main() {\n  List values = [1, 2, 3]\n  out std::len(values[1:std::len(values)])\n  return 0\n}";
        let artifact = compile_linked_artifact(source).unwrap();
        assert_eq!(run_linked_artifact(&artifact, vec![]).unwrap().stdout, "2");
    }

    #[test]
    fn linked_compiler_accepts_compound_vtime_parameter() {
        let source = "func anys VTime bump(anys VTime pos) {\n  pos += 1\n  pos++\n  return pos\n}\nAVInt std::main() {\n  out bump(5)\n  return 0\n}";
        let artifact = compile_linked_artifact(source).unwrap();
        assert_eq!(run_linked_artifact(&artifact, vec![]).unwrap().stdout, "7");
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

    #[test]
    fn ico_images_are_lowered_to_pe_icon_resources() {
        let icon = parse_icon_resources(&minimal_icon()).unwrap();
        assert_eq!(icon.images.len(), 1);
        assert_eq!(icon.images[0].0, 1);
        assert_eq!(icon.images[0].1.len(), 48);
        assert_eq!(icon.group.len(), 20);
        assert_eq!(&icon.group[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(&icon.group[18..], &1_u16.to_le_bytes());

        let mut truncated = minimal_icon();
        truncated.truncate(30);
        assert_eq!(
            parse_icon_resources(&truncated).unwrap_err(),
            "Windows icon image 1 extends beyond the file"
        );
    }

    #[test]
    fn native_build_config_stages_a_relative_windows_icon() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "apl_windows_resources_{}_{}",
            std::process::id(),
            unique
        ));
        let source = directory.join("editor.apl");
        let icon = directory.join("assets").join("editor.ico");
        let package = directory.join("package");
        fs::create_dir_all(icon.parent().unwrap()).unwrap();
        fs::write(&source, "AVInt std::main() { return 0 }").unwrap();
        fs::write(&icon, minimal_icon()).unwrap();
        fs::write(
            source.with_extension("build.toml"),
            "format = 1\n\n[windows]\nicon = \"assets/editor.ico\"\n",
        )
        .unwrap();

        let config = stage_windows_resources(&source, &package).unwrap();
        let staged = config.icon_path.unwrap();
        assert_eq!(staged, package.join("resources").join("app.ico"));
        assert_eq!(fs::read(staged).unwrap(), minimal_icon());
        let resource = fs::read(package.join("resources").join("app.res")).unwrap();
        assert!(resource.len() > WINDOWS_BUILD_METADATA.len());
        assert!(resource
            .windows(WINDOWS_BUILD_METADATA.len())
            .any(|window| window == WINDOWS_BUILD_METADATA));
        let _ = fs::remove_dir_all(directory);
    }

    #[cfg(windows)]
    unsafe extern "system" fn raw_memory_test_add(left: i64, right: i64) -> i64 {
        left + right
    }

    #[cfg(not(windows))]
    unsafe extern "C" fn raw_memory_test_add(left: i64, right: i64) -> i64 {
        left + right
    }

    #[test]
    fn compose_program_puts_prelude_first() {
        let combined = compose_program("func anys VTime apl.ok() {\n  return true\n}", "out apl.ok()");
        assert!(combined.starts_with("func anys VTime apl.ok()"));
        assert!(combined.contains("out apl.ok()"));
    }

    #[test]
    fn self_hosted_executable_uses_std_main_and_std_prefixes() {
        let source = r#"
            AVInt std::main() {
              AVInt answer = std::int("42")
              out answer
              return 0
            }
        "#;
        let artifact = compile_linked_artifact(source).unwrap();
        assert_eq!(run_linked_artifact(&artifact, vec![]).unwrap().stdout, "42");

        let bare = r#"
            AVInt std::main() {
              AVInt answer = int("42")
              return 0
            }
        "#;
        assert!(compile_linked_artifact(bare).is_err());

        let missing_main_prefix = "AVInt main() {\n  return 0\n}";
        let error = compile_linked_artifact(missing_main_prefix).unwrap_err();
        assert!(format!("{error:?}").contains("std:: prefix required for main"));
    }

    #[test]
    fn bootstrap_compiler_request_frames_named_libraries() {
        assert_eq!(
            bootstrap_compiler_input("out 1", &[]),
            vec!["out 1".to_owned()]
        );

        let libraries = vec![
            NamedLibrary {
                name: "math".to_owned(),
                artifact: "APLMOD3:math".to_owned(),
            },
            NamedLibrary {
                name: "unsafe.memory".to_owned(),
                artifact: "APLMOD3:memory\n\0".to_owned(),
            },
        ];
        assert_eq!(
            bootstrap_compiler_input("include >> math\nout math.answer()", &libraries),
            vec![
                BOOTSTRAP_COMPILER_LIBRARY_REQUEST.to_owned(),
                "2".to_owned(),
                "math".to_owned(),
                "APLMOD3:math".to_owned(),
                "unsafe.memory".to_owned(),
                "APLMOD3:memory\n\0".to_owned(),
                "include >> math\nout math.answer()".to_owned(),
            ]
        );
    }

    #[test]
    fn native_input_protocol_preserves_value_boundaries() {
        let values = vec![
            "line1\nline2".to_owned(),
            "\u{410}\u{41f}".to_owned(),
            String::new(),
        ];
        assert_eq!(
            encode_native_input(&values),
            b"\0APLIN1:3:11:line1\nline24:\xD0\x90\xD0\x9F0:"
        );
    }

    #[test]
    fn source_library_resolution_is_local_and_preserves_dotted_names() {
        let source = "include >> unsafe.memory\ninclude >> base\ninclude >> unsafe.memory\nout 1";
        assert_eq!(
            requested_external_libraries(source).unwrap(),
            vec!["unsafe.memory"]
        );

        let source_path = Path::new("missing_project").join("program.apl");
        let error = resolve_named_libraries(&source_path, source).unwrap_err();
        assert!(matches!(
            error,
            CompileError::LibraryNotFound { name, searched }
                if name == "unsafe.memory"
                    && searched.first() == Some(&Path::new("missing_project")
                            .join("libraries")
                            .join("unsafe.memory.aplmod"))
        ));

        let CompileError::Bootstrap(message) =
            requested_external_libraries("AVInt value 1").unwrap_err()
        else {
            panic!("expected APL parser diagnostic from library discovery");
        };
        assert_eq!(message, "parse error at 1:13: declaration expects =");
    }

    #[test]
    fn installed_library_directory_follows_the_compiler_executable() {
        assert_eq!(
            library_search_directories(
                Path::new("project").join("program.apl").as_path(),
                Some(Path::new("installation").join("apl.exe").as_path()),
            ),
            vec![
                Path::new("project").join("libraries"),
                Path::new("installation").join("libraries"),
            ]
        );
        assert_eq!(
            library_search_directories(
                Path::new("installation").join("program.apl").as_path(),
                Some(Path::new("installation").join("apl.exe").as_path()),
            ),
            vec![Path::new("installation").join("libraries")]
        );
    }

    #[test]
    fn developer_binary_discovers_workspace_libraries() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "apl_library_workspace_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(root.join("crates/apl_runtime")).unwrap();
        fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();

        let source = root.join("outside/project.apl");
        let executable = root.join("target/release/apl_studio.exe");
        let directories = library_search_directories(&source, Some(&executable));
        assert_eq!(
            directories.get(directories.len() - 2),
            Some(&root.join("build/libraries"))
        );
        assert_eq!(directories.last(), Some(&root.join("libraries")));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn library_discovery_protocol_is_length_framed_and_validated() {
        assert_eq!(
            parse_library_discovery_output("APLLIB1:OK:2:4:math13:unsafe.memory").unwrap(),
            vec!["math", "unsafe.memory"]
        );

        let CompileError::Bootstrap(message) =
            parse_library_discovery_output("APLLIB1:FAIL:1:11:bad: source").unwrap_err()
        else {
            panic!("expected discovery diagnostic");
        };
        assert_eq!(message, "bad: source");

        for malformed in [
            "unknown",
            "APLLIB1:MAYBE:0:",
            "APLLIB1:OK:x:",
            "APLLIB1:OK:1:4:abc",
            "APLLIB1:OK:0:trailing",
            "APLLIB1:FAIL:0:",
        ] {
            assert!(matches!(
                parse_library_discovery_output(malformed),
                Err(CompileError::Bootstrap(_))
            ));
        }
    }

    #[test]
    fn runtime_prelude_is_valid_apl() {
        let program = apl_parser::parse_program(STANDARD_PRELUDE).unwrap();
        apl_core::validate_program(&program).unwrap();
    }

    #[test]
    fn standard_prelude_includes_runtime_and_lexer_modules() {
        assert!(STANDARD_PRELUDE.contains("func apl.pow_int"));
        assert!(STANDARD_PRELUDE.contains("func lexer.tokenize"));
        assert!(STANDARD_PRELUDE.contains("func lexer.tokenize_with_offsets"));
        assert!(STANDARD_PRELUDE.contains("func lexer.position_at"));
        assert!(STANDARD_PRELUDE.contains("func parser.parse_source"));
        assert!(STANDARD_PRELUDE.contains("func parser.parse_source_with_positions"));
        assert!(STANDARD_PRELUDE.contains("func parser.node_token_index"));
        assert!(STANDARD_PRELUDE.contains("func rawlower.lower"));
        assert!(STANDARD_PRELUDE.contains("func parser.diagnostic"));
        assert!(STANDARD_PRELUDE.contains("func parser.source_diagnostic"));
        assert!(STANDARD_PRELUDE.contains("func classlower.lower"));
        assert!(STANDARD_PRELUDE.contains("func checker.validate_report"));
        assert!(STANDARD_PRELUDE.contains("func ir.compile_source"));
        assert!(STANDARD_PRELUDE.contains("func linker.link_image"));
        assert!(STANDARD_PRELUDE.contains("func verifier.loaded_image_is_valid"));
        assert!(STANDARD_PRELUDE.contains("func vm.run_source"));
        assert!(STANDARD_PRELUDE.contains("func artifact.encode_loaded_report"));
        assert!(STANDARD_PRELUDE.contains("func artifact.wrap_value"));
        assert!(STANDARD_PRELUDE.contains("func native.lower_loaded_image_report"));
        assert!(STANDARD_PRELUDE.contains("func native.lower_linked_artifact_report"));
        assert!(STANDARD_PRELUDE.contains("func native.decode_image_report"));
        assert!(STANDARD_PRELUDE.contains("func abi.lower_image_report"));
        assert!(STANDARD_PRELUDE.contains("func abi.lower_encoded_report"));
        assert!(STANDARD_PRELUDE.contains("func abi.decode_image_report"));
        assert!(STANDARD_PRELUDE.contains("func assembly.emit_image_report"));
        assert!(STANDARD_PRELUDE.contains("func assembly.emit_encoded_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.compile_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.check_error"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.located_check_error"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.requested_libraries_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.artifact_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.artifact_image_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.run_artifact_image_with_input_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.loaded_image_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.linked_artifact_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.load_linked_artifact_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.linked_artifact_manifest_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.module_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.load_module_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.linked_artifact_with_module_report"));
        assert!(STANDARD_PRELUDE
            .contains("func bootstrap.linked_artifact_with_module_and_libraries_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.run_linked_artifact_with_input_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.run_loaded_image_with_input_report"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.run_with_input"));
        assert!(STANDARD_PRELUDE.contains("func bootstrap.run_with_input_report"));
    }

    #[test]
    fn generated_main_uses_precompiled_ast_without_parser() {
        let source = compose_program(
            STANDARD_PRELUDE,
            "AVInt value = apl.pow_int(2, 3)\nout value",
        );
        let program = apl_parser::parse_program(&source).unwrap();
        apl_core::validate_program(&program).unwrap();
        let ir = apl_ir::encode_program(&program).unwrap();

        let rendered = render_main(&ir);

        assert!(rendered.contains("COMPILED_APL_IR"));
        assert!(rendered.contains("run_ir_bytes"));
        assert!(rendered.contains("stdin.is_terminal()"));
        assert!(!rendered.contains("parse_program"));
        assert!(!rendered.contains("PROGRAM_SOURCE"));
    }

    #[test]
    fn apl_bootstrap_compiles_and_runs_portable_artifact() {
        let artifact = compile_linked_artifact(
            "func anys VTime inc(anys VTime x) {\n  return x + 1\n}\nAVInt value = input\nout inc(value)",
        )
        .unwrap();

        assert!(artifact.starts_with(LINKED_ARTIFACT_PROTOCOL));
        let output = run_linked_artifact(&artifact, vec!["4".to_owned()]).unwrap();
        assert_eq!(output.stdout, "5");
    }

    #[test]
    fn inferred_av_declarations_and_named_input_survive_portable_linking() {
        let source = "AVInt std::main() {\n  x := 4\n  y := x + 2\n  items := [1, 2]\n  AVInt a = input sell\n  out y\n  out \"|\"\n  out std::get(items, 1)\n  out \"|\"\n  out a\n  return 0\n}";
        let artifact = compile_linked_artifact(source).unwrap();
        let output = run_linked_artifact_with_arguments(
            &artifact, vec![], &["-sell".into(), "1234".into()]
        ).unwrap();
        assert_eq!(output.stdout, "6|2|1234");

        let second = compile_linked_artifact(
            "AVInt std::main() {\n  x := \"text\"\n  out x\n  return 0\n}"
        ).unwrap();
        assert_eq!(run_linked_artifact(&second, vec![]).unwrap().stdout, "text");

        let separate_scopes = compile_linked_artifact(
            "func AVInt first() {\n  a := 1\n  x := a\n  return x\n}\nfunc AVStr second() {\n  a := \"text\"\n  x := a\n  return x\n}\nAVInt std::main() {\n  out first()\n  out \"|\"\n  out second()\n  return 0\n}"
        ).unwrap();
        assert_eq!(run_linked_artifact(&separate_scopes, vec![]).unwrap().stdout, "1|text");

        for source in [
            "AVInt std::main() {\n  x := input sell\n  return 0\n}",
            "AVInt std::main() {\n  ASVInt hidden = secret input\n  x := hidden\n  return 0\n}",
            "AVInt std::main() {\n  x := 4\n  x = \"wrong\"\n  return 0\n}",
        ] {
            assert!(compile_linked_artifact(source).is_err(), "accepted {source}");
        }
    }

    #[test]
    fn station_source_reaches_explicit_runtime_boundary() {
        let source = "station inbox {\n  write AVInt value = 0\n}\nAVInt std::main() {\n  return 0\n}";
        let artifact = compile_linked_artifact(source).unwrap();
        assert!(artifact.contains("s7:STATION"), "station declaration was dropped from linked artifact");
        let run_error = run_linked_artifact(&artifact, vec![]).unwrap_err();
        assert!(format!("{run_error:?}").contains("thread scheduler is not connected"), "{run_error:?}");
        let error = lower_linked_artifact_to_native_ir(&artifact).unwrap_err();
        assert!(format!("{error:?}").contains("thread bodies require the host scheduler"), "{error:?}");

        let unknown = "station inbox {\n  links missing\n}\nAVInt std::main() {\n  return 0\n}";
        let error = compile_linked_artifact(unknown).unwrap_err();
        assert!(format!("{error:?}").contains("unknown station"), "{error:?}");

        let shared = "station a {\n  read AVInt value = 1\n}\nstation b {\n  write AVInt value = 2\n}\nAVInt std::main() {\n  return 0\n}";
        let error = compile_linked_artifact(shared).unwrap_err();
        assert!(format!("{error:?}").contains("belongs to both"), "{error:?}");
    }

    #[test]
    fn thread_source_checks_routes_before_execution_boundary() {
        let source = "thread courier {\n  AVInt delivered = 0\n  start depot\n  go inbox when ready == true\n  out \"done\"\n}\nstation depot {\n  links inbox\n}\nstation inbox {\n  read AVBool ready = true\n}\nAVInt std::main() {\n  return 0\n}";
        let artifact = compile_linked_artifact(source).unwrap();
        assert!(artifact.contains("s6:THREAD"), "thread body was dropped from linked artifact");
        assert_eq!(run_linked_artifact(&artifact, vec![]).unwrap().stdout, "done");
        let error = lower_linked_artifact_to_native_ir(&artifact).unwrap_err();
        assert!(format!("{error:?}").contains("thread bodies require the host scheduler"), "{error:?}");

        let invalid = "station depot {\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  go inbox\n}\nAVInt std::main() {\n  return 0\n}";
        let error = compile_linked_artifact(invalid).unwrap_err();
        assert!(format!("{error:?}").contains("cannot go"), "{error:?}");

        let conflicting = "station depot {\n  read AVInt value = 1\n}\nthread courier {\n  AVInt value = 0\n  start depot\n}\nAVInt std::main() {\n  return 0\n}";
        let error = compile_linked_artifact(conflicting).unwrap_err();
        assert!(format!("{error:?}").contains("conflicts with a station field"), "{error:?}");
    }

    #[test]
    fn linked_artifact_honors_base_composition_directives() {
        let artifact = compile_linked_artifact(
            "include >> base\nexclude \"pick\" << base\nexclude \"len\" << base\nout 42",
        )
        .unwrap();

        assert!(artifact.starts_with(LINKED_ARTIFACT_PROTOCOL));
        assert!(!artifact.contains("Include"));
        assert!(!artifact.contains("Exclude"));
        assert_eq!(run_linked_artifact(&artifact, vec![]).unwrap().stdout, "42");
        assert_eq!(
            inspect_linked_artifact(&artifact).unwrap(),
            "manifest APLMAN1\nbase\n  exclude pick\n  exclude len\n"
        );

        let CompileError::Runtime(apl_runtime::RuntimeError::Failed(message)) =
            compile_linked_artifact("exclude \"len\" << base\nout len([1])").unwrap_err()
        else {
            panic!("expected excluded base symbol to fail before artifact emission");
        };
        assert_eq!(
            message,
            "semantic error at 2:1: excluded symbol `len` from library `base`"
        );
    }

    #[test]
    fn linked_artifact_lowers_to_inspectable_native_ir() {
        let linked = compile_linked_artifact(
            "func anys VTime double(anys VTime value) {\n  return value * 2\n}\nAVInt answer = double(21)\nout answer",
        )
        .unwrap();
        let lowered = lower_linked_artifact_to_native_ir(&linked).unwrap();

        assert!(lowered.starts_with(NATIVE_IR_PROTOCOL));

        let description = inspect_native_ir(&lowered).unwrap();
        assert!(description.starts_with("low-ir APLLOW1\nentry\n"));
        assert!(description.contains("[CALL_SLOT, 0, 1]"));
        assert!(description.contains("slot 0 double[value]"));
        assert!(description.contains("[BINARY, *]"));
        assert!(description.contains("manifest [APLMAN1, [[base, []]]]"));

        assert!(matches!(
            inspect_native_ir("BAD"),
            Err(CompileError::Runtime(apl_runtime::RuntimeError::Failed(message)))
                if message == "invalid low IR header"
        ));
    }

    #[test]
    fn native_ir_lowers_to_inspectable_platform_abi() {
        let linked = compile_linked_artifact(
            "func anys VTime double(anys VTime value) {\n  return value * 2\n}\nAVInt answer = double(21)\nout answer",
        )
        .unwrap();
        let low_ir = lower_linked_artifact_to_native_ir(&linked).unwrap();
        let lowered = lower_native_ir_to_abi(&low_ir, WINDOWS_X64_TARGET).unwrap();

        assert!(lowered.starts_with(NATIVE_ABI_PROTOCOL));

        let description = inspect_native_abi(&lowered).unwrap();
        assert!(description
            .starts_with("native-abi APLABI1\ntarget x86_64-pc-windows-msvc win64\nconstants\n"));
        assert!(description.contains("CALL_SLOT [8, 0, 1]"));
        assert!(description.contains("slot 0 double refs="));
        assert!(description.contains("BINARY [6, 10]"));
        assert!(description.contains("manifest [APLMAN1, [[base, []]]]"));

        let CompileError::Runtime(apl_runtime::RuntimeError::Failed(message)) =
            lower_native_ir_to_abi(&low_ir, "not-a-target").unwrap_err()
        else {
            panic!("expected unsupported ABI target failure");
        };
        assert_eq!(message, "unsupported native target: not-a-target");

        assert!(matches!(
            inspect_native_abi("BAD"),
            Err(CompileError::Runtime(apl_runtime::RuntimeError::Failed(message)))
                if message == "invalid native ABI header"
        ));
    }

    #[test]
    fn native_abi_emits_platform_assembly() {
        let linked = compile_linked_artifact(
            "func anys VTime double(anys VTime value) {\n  return value * 2\n}\nAVInt answer = double(21)\nout answer",
        )
        .unwrap();
        let low_ir = lower_linked_artifact_to_native_ir(&linked).unwrap();
        let native_abi = lower_native_ir_to_abi(&low_ir, WINDOWS_X64_TARGET).unwrap();
        let assembly = emit_assembly_from_native_abi(&native_abi).unwrap();

        assert!(assembly.starts_with(
            "# APLASM1 runtime-abi=2 target=x86_64-pc-windows-msvc\n.intel_syntax noprefix\n.text\n"
        ));
        assert!(assembly.contains(".globl apl_program_entry"));
        assert!(assembly.contains("sub rsp, 40"));
        assert!(assembly.contains("call apl_fn_0"));
        assert!(assembly.contains("call apl_rt_binary_load_const\n"));
        assert!(assembly.contains("call apl_rt_finish"));
        assert!(assembly.contains(".section .rdata,\"dr\""));

        assert!(matches!(
            emit_assembly_from_native_abi("BAD"),
            Err(CompileError::Runtime(apl_runtime::RuntimeError::Failed(message)))
                if message == "invalid native ABI header"
        ));
    }

    #[test]
    fn generated_host_x64_assembly_is_accepted_by_rustc() {
        if std::env::consts::ARCH != "x86_64" {
            return;
        }

        let target = if cfg!(windows) {
            WINDOWS_X64_TARGET
        } else {
            LINUX_X64_TARGET
        };
        let source = r#"using namespace std
func anys VTime inc(anys VTime value) {
  return value + 1
}
AVInt std::main() {
  AVInt x = 0
  AVInt limit = 2
  while (x < limit) (3) {
    x += 1
  }
  x -= 1
  List values = [x, 2]
  AVInt index = 0
  out get(values, index + 1)
  pick(values): item {
    out inc(item)
  }
  return 0
}"#;
        let assembly =
            compile_assembly_for_source(Path::new("assembly_smoke.apl"), source, target).unwrap();
        assert!(assembly.contains("call apl_rt_public_int_literal_slot\n"));
        assert!(assembly.contains("call apl_rt_public_int_compare_names\n"));
        assert!(assembly.contains("call apl_rt_public_int_simple_loop\n"));
        assert!(assembly.contains("call apl_rt_public_list_get_offset\n"));
        assert!(assembly.contains("  add r10, r11\n"));
        assert!(assembly.contains("  sub r10, r11\n"));
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "apl_assembly_smoke_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(&directory).unwrap();
        let assembly_path = directory.join("program.s");
        let source_path = directory.join("main.rs");
        let executable_path = directory.join(format!("smoke{}", std::env::consts::EXE_SUFFIX));
        fs::write(&assembly_path, assembly).unwrap();

        let symbols = [
            "apl_rt_push_const",
            "apl_rt_push_none",
            "apl_rt_input",
            "apl_rt_secret_input",
            "apl_rt_load",
            "apl_rt_unary",
            "apl_rt_binary",
            "apl_rt_binary_const",
            "apl_rt_binary_load_const",
            "apl_rt_binary_load",
            "apl_rt_builtin_get",
            "apl_rt_builtin_get_named",
            "apl_rt_builtin_split",
            "apl_rt_builtin_join",
            "apl_rt_builtin_contains",
            "apl_rt_builtin_pow",
            "apl_rt_builtin_add",
            "apl_rt_builtin_len",
            "apl_rt_builtin_typeof",
            "apl_rt_builtin_ord",
            "apl_rt_builtin_char",
            "apl_rt_builtin_pop",
            "apl_rt_builtin_int",
            "apl_rt_builtin_float",
            "apl_rt_builtin_bool",
            "apl_rt_builtin_str",
            "apl_rt_builtin_bytes",
            "apl_rt_builtin_json",
            "apl_rt_builtin_encode",
            "apl_rt_builtin_set",
            "apl_rt_list",
            "apl_rt_index",
            "apl_rt_slice",
            "apl_rt_self",
            "apl_rt_tag",
            "apl_rt_declare",
            "apl_rt_declare_list",
            "apl_rt_declare_vtime",
            "apl_rt_assign",
            "apl_rt_public_int_literal_slot",
            "apl_rt_public_int_compare_names",
            "apl_rt_public_int_simple_loop",
            "apl_rt_public_list_get_offset",
            "apl_rt_info_assign",
            "apl_rt_drop",
            "apl_rt_secretup",
            "apl_rt_out",
            "apl_rt_stop",
            "apl_rt_fail",
            "apl_rt_return",
            "apl_rt_branch_false",
            "apl_rt_scope_enter",
            "apl_rt_scope_exit",
            "apl_rt_unwind",
            "apl_rt_loop_enter",
            "apl_rt_loop_enter_dynamic",
            "apl_rt_loop_check",
            "apl_rt_loop_exit",
            "apl_rt_pick_enter",
            "apl_rt_pick_next",
            "apl_rt_pick_exit",
            "apl_rt_function_enter",
            "apl_rt_finish",
        ];
        let mut wrapper = format!(
            "use std::arch::global_asm;\nglobal_asm!(include_str!({:?}));\n",
            assembly_path.to_string_lossy()
        );
        for symbol in symbols {
            wrapper.push_str(&format!(
                "#[no_mangle] pub extern \"C\" fn {symbol}() -> i32 {{ 0 }}\n"
            ));
        }
        wrapper.push_str("fn main() {}\n");
        fs::write(&source_path, wrapper).unwrap();

        let output = std::process::Command::new("rustc")
            .arg("--edition=2021")
            .arg(&source_path)
            .arg("-o")
            .arg(&executable_path)
            .output()
            .unwrap();
        let _ = fs::remove_dir_all(&directory);

        assert!(
            output.status.success(),
            "rustc rejected generated assembly:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn linked_artifact_bridge_preserves_empty_input_lines() {
        let artifact = compile_linked_artifact(
            "AVStr first = input\nAVStr second = input\nout len(first)\nout second",
        )
        .unwrap();

        let output =
            run_linked_artifact(&artifact, vec![String::new(), "kept".to_owned()]).unwrap();
        assert_eq!(output.stdout, "0kept");
    }

    #[test]
    fn linked_artifact_bridge_preserves_stop_and_fail_outcomes() {
        let stopped =
            compile_linked_artifact("out \"before\"\nstop \"done\"\nout \"after\"").unwrap();
        assert_eq!(
            run_linked_artifact_report(&stopped, vec![]).unwrap(),
            LinkedRunReport {
                status: LinkedRunStatus::Stop,
                output: vec!["before".to_owned(), "done".to_owned()],
                exit_code: None,
            }
        );
        let stopped_output = run_linked_artifact(&stopped, vec![]).unwrap();
        assert_eq!(stopped_output.stdout, "beforedone");

        let failed =
            compile_linked_artifact("out \"before\"\nfail \"bad\"\nout \"after\"").unwrap();
        assert_eq!(
            run_linked_artifact_report(&failed, vec![]).unwrap(),
            LinkedRunReport {
                status: LinkedRunStatus::Fail,
                output: vec!["before".to_owned(), "bad".to_owned()],
                exit_code: None,
            }
        );
        let CompileError::Runtime(apl_runtime::RuntimeError::Failed(reason)) =
            run_linked_artifact(&failed, vec![]).unwrap_err()
        else {
            panic!("expected linked APL failure");
        };
        assert_eq!(reason, "bad");
    }

    #[test]
    fn linked_artifact_preserves_explicit_error_code() {
        let source = r#"using namespace std
func anys VTime failer() {
  return(ERR=["boom"][7])
}
AVInt std::main() {
  failer()
  return 0
}"#;
        let artifact = compile_linked_artifact_for_source(Path::new("error.apl"), source).unwrap();
        let report = run_linked_artifact_report(&artifact, vec![]).unwrap();
        assert_eq!(report.status, LinkedRunStatus::Fail);
        assert_eq!(report.output, vec!["boom".to_owned()]);
        assert_eq!(report.exit_code, Some(7));

        let CompileError::Runtime(apl_runtime::RuntimeError::FailedWithCode { message, code }) =
            run_linked_artifact(&artifact, vec![]).unwrap_err()
        else {
            panic!("expected explicit APL error code");
        };
        assert_eq!(message, "boom");
        assert_eq!(code, 7);
    }

    #[test]
    fn linked_run_protocol_is_length_framed_and_validated() {
        assert_eq!(
            parse_linked_run_report("APLRUN2:STOP::3:0:6:Привет4:a\0:b").unwrap(),
            LinkedRunReport {
                status: LinkedRunStatus::Stop,
                output: vec![String::new(), "Привет".to_owned(), "a\0:b".to_owned()],
                exit_code: None,
            }
        );

        for malformed in [
            "unknown",
            "APLRUN2:BAD::0:",
            "APLRUN2:OK::x:",
            "APLRUN2:OK::1:4:abc",
            "APLRUN2:OK::0:trailing",
        ] {
            assert!(matches!(
                parse_linked_run_report(malformed),
                Err(CompileError::Bootstrap(_))
            ));
        }
    }

    #[test]
    fn linked_artifact_report_preserves_arbitrary_output_fragments() {
        let artifact = compile_linked_artifact(
            r#"out ""
out "Привет"
out "a\0:b""#,
        )
        .unwrap();
        let report = run_linked_artifact_report(&artifact, vec![]).unwrap();

        assert_eq!(
            report,
            LinkedRunReport {
                status: LinkedRunStatus::Ok,
                output: vec![String::new(), "Привет".to_owned(), "a\0:b".to_owned()],
                exit_code: None,
            }
        );
        assert_eq!(
            run_linked_artifact(&artifact, vec![]).unwrap().stdout,
            "Приветa\0:b"
        );

        assert_eq!(
            run_linked_artifact_report("BAD", vec![]).unwrap(),
            LinkedRunReport {
                status: LinkedRunStatus::Fail,
                output: vec!["invalid linked artifact header".to_owned()],
                exit_code: None,
            }
        );
    }

    #[test]
    fn linked_artifact_includes_apl_runtime_module() {
        let artifact =
            compile_linked_artifact("AVInt value = apl.pow_int(3, 4)\nout value").unwrap();

        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "81");
    }

    #[test]
    fn linked_artifact_accepts_an_explicit_apl_module() {
        let artifact = compile_linked_artifact_with_module(
            "func anys VTime module.double(anys VTime value) {\n  return value * 2\n}",
            "out module.double(21)",
        )
        .unwrap();

        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "42");
    }

    #[test]
    fn precompiled_apl_module_links_without_module_source() {
        let module = compile_module_artifact(
            "func anys VTime module.add_one(anys VTime value) {\n  return value + 1\n}\nfunc anys VTime module.twice(anys VTime value) {\n  return module.add_one(module.add_one(value))\n}",
        )
        .unwrap();
        assert!(module.starts_with("APLMOD3:"));

        let artifact =
            compile_linked_artifact_with_precompiled_module(&module, "out module.twice(40)")
                .unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "42");
    }

    #[test]
    fn named_library_include_and_exclude_control_exports() {
        let math = compile_module_artifact(
            "func anys VTime math.internal(anys VTime value) {\n  return value + 1\n}\nfunc anys VTime math.answer() {\n  return math.internal(41)\n}",
        )
        .unwrap();
        let libraries = vec![NamedLibrary {
            name: "math".to_owned(),
            artifact: math,
        }];

        let artifact = compile_linked_artifact_with_libraries(
            "include >> math\nexclude \"internal\" << math\nout math.answer()",
            &libraries,
        )
        .unwrap();
        assert_eq!(run_linked_artifact(&artifact, vec![]).unwrap().stdout, "42");
        assert_eq!(
            inspect_linked_artifact(&artifact).unwrap(),
            "manifest APLMAN1\nbase\nmath\n  exclude math.internal\n"
        );

        let excluded = compile_linked_artifact_with_libraries(
            "include >> math\nexclude \"internal\" << math\nout math.internal(1)",
            &libraries,
        )
        .unwrap_err();
        assert!(matches!(
            excluded,
            CompileError::Runtime(apl_runtime::RuntimeError::Failed(message))
                if message == "semantic error at 3:1: excluded symbol `math.internal` from library `math`"
        ));

        let qualified = compile_linked_artifact_with_libraries(
            "include >> math\nexclude \"math.internal\" << math\nout math.answer()",
            &libraries,
        )
        .unwrap_err();
        assert!(matches!(
            qualified,
            CompileError::Runtime(apl_runtime::RuntimeError::Failed(message))
                if message.contains("invalid public symbol `math.internal`")
        ));

        let missing_include =
            compile_linked_artifact_with_libraries("out math.answer()", &libraries).unwrap_err();
        assert!(matches!(
            missing_include,
            CompileError::Runtime(apl_runtime::RuntimeError::Failed(message))
                if message == "semantic error at 1:1: unknown function `math.answer`"
        ));
    }

    #[test]
    fn exclude_rejects_ambiguous_public_library_names() {
        let library = compile_module_artifact(
            "func anys VTime math.left.hidden() {\n  return 1\n}\nfunc anys VTime math.right.hidden() {\n  return 2\n}",
        )
        .unwrap();
        let libraries = vec![NamedLibrary {
            name: "math".to_owned(),
            artifact: library,
        }];

        let error = compile_linked_artifact_with_libraries(
            "include >> math\nexclude \"hidden\" << math\nout 1",
            &libraries,
        )
        .unwrap_err();
        assert!(matches!(
            error,
            CompileError::Runtime(apl_runtime::RuntimeError::Failed(message))
                if message.contains("ambiguous symbol `hidden` in library `math`")
        ));
    }

    #[test]
    fn nc_accepts_identifier_namespaces_with_multiple_libraries() {
        let math = compile_module_artifact("func anys VTime math.sqrt(anys VTime value) {\n  return value\n}").unwrap();
        let random = compile_module_artifact(
            "func anys VTime random.integer(anys VTime seed, anys VTime minimum, anys VTime maximum) {\n  return seed\n}",
        )
        .unwrap();
        let libraries = vec![
            NamedLibrary {
                name: "math".to_owned(),
                artifact: math,
            },
            NamedLibrary {
                name: "random".to_owned(),
                artifact: random,
            },
        ];
        let source = r#"include >> math
include >> random
nc math, std

AVInt main() {
  out sqrt(random::integer(input, 1, 1001))
  return 0
}
"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec!["81".to_owned()]).unwrap();
        assert_eq!(output.stdout, "81");
    }

    #[test]
    fn classes_have_stable_identity_fields_methods_and_output_hooks() {
        let classes = compile_module_artifact(include_str!("../../../libraries/classes.apl"))
            .expect("classes module");
        let libraries = vec![NamedLibrary {
            name: "classes".to_owned(),
            artifact: classes,
        }];
        let source = r#"include >> classes
class Machine {
  AVStr color = "unknown"
  func anys VTime __init__(anys VTime color) {
    self.color = color
  }
  func anys VTime recolor(anys VTime color) {
    self.color = color
  }
  func anys VTime __out__() {
    out self.color
  }
}
AVInt std::main() {
  Machine red = Machine("red")
  Machine green = Machine("green")
  VTime alias = red
  alias.recolor("blue")
  out red
  out ":"
  out classes::id(red) == classes::id(alias)
  out ":"
  out classes::id(red) != classes::id(green)
  return 0
}"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "blue:true:true");
    }

    #[test]
    fn classes_dispatch_overrides_polymorphically_and_exclude_inherited_methods() {
        let classes = compile_module_artifact(include_str!("../../../libraries/classes.apl"))
            .expect("classes module");
        let libraries = vec![NamedLibrary {
            name: "classes".to_owned(),
            artifact: classes,
        }];
        let source = r#"include >> classes
class Operation {
  AVStr name = ""
  func anys VTime __init__(anys VTime name) {
    self.name = name
  }
  func anys VTime label() {
    return self.name
  }
  func anys VTime removed() {
    return "base"
  }
  func anys VTime __out__() {
    out self.label()
  }
}
class Special {
  class::inheritance "Operation"
  class::exclude "removed" method >> Operation
  AVStr suffix = "!"
  func anys VTime __init__(anys VTime name, anys VTime suffix) {
    self.name = name
    self.suffix = suffix
  }
  override func anys VTime label() {
    return self.name + self.suffix
  }
  override func anys VTime __out__() {
    out self.label()
  }
}
AVInt std::main() {
  Operation value = Special("APL", "!")
  out value.label()
  out ":"
  out value
  out ":"
  out classes::type(value)
  out ":"
  out classes::is_a(value, "Operation")
  return 0
}"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "APL!:APL!:Special:true");

        let missing_override = r#"include >> classes
class Base {
  func anys VTime __init__() {
  }
  func anys VTime work() {
    return 1
  }
}
class Child {
  class::inheritance "Base"
  func anys VTime __init__() {
  }
  func anys VTime work() {
    return 2
  }
}
AVInt std::main() {
  return 0
}"#;
        let error =
            compile_linked_artifact_with_libraries(missing_override, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("method `work` requires override"));

        let missing_init = r#"include >> classes
class Empty {
  AVInt value = 0
}
AVInt std::main() {
  return 0
}"#;
        let error = compile_linked_artifact_with_libraries(missing_init, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("requires exactly one __init__"));

        let excluded_call = r#"include >> classes
class Base {
  func anys VTime __init__() {
  }
  func anys VTime removed() {
    return 1
  }
}
class Child {
  class::inheritance "Base"
  class::exclude "removed" method >> Base
  func anys VTime __init__() {
  }
}
AVInt std::main() {
  Child value = Child()
  out value.removed()
  return 0
}"#;
        let error = compile_linked_artifact_with_libraries(excluded_call, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("unknown function `value.removed`"));
    }

    #[test]
    fn class_fields_preserve_secret_protection_through_output_hooks() {
        let classes = compile_module_artifact(include_str!("../../../libraries/classes.apl"))
            .expect("classes module");
        let libraries = vec![NamedLibrary {
            name: "classes".to_owned(),
            artifact: classes,
        }];
        let source = r#"include >> classes
class Vault {
  ASVStr token = ""
  func anys VTime __init__(anys VTime token) {
    self.token = token
  }
  func anys VTime __out__() {
    out self.token
  }
}
AVInt std::main() {
  ASVStr hidden = "secret"
  Vault vault = Vault(hidden)
  out vault
  return 0
}"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "DENIED");
    }

    #[test]
    fn linked_runtime_keeps_utf16_bytes_intact() {
        // This deliberately goes through the self-hosted linker and VM.  The
        // direct Rust runtime covered this already; the bootstrap VM used to
        // coerce Bytes a second time and encoded their rendered form instead.
        let source = r#"AVInt std::main() {
  AVBytes wide = std::windows_utf16("A")
  out std::len(wide)
  out ":"
  out wide[0]
  out ":"
  out wide[3]
  return 0
}"#;

        let artifact = compile_linked_artifact(source).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "4:65:0");
    }

    #[test]
    fn linked_raw_memory_writes_little_endian_scalars() {
        let raw_memory = compile_module_artifact(include_str!("../../../libraries/raw_memory.apl"))
            .expect("raw-memory module");
        let libraries = vec![NamedLibrary {
            name: "raw_memory".to_owned(),
            artifact: raw_memory,
        }];
        let source = r#"include >> raw_memory
AVInt std::main() {
  VTime pointer = memory::malloc(4)
  memory::write_le(pointer, 0, 305419896, 4)
  AVBytes raw = memory::read(pointer, 0, 4)
  out raw[0]
  out ":"
  out raw[1]
  out ":"
  out raw[2]
  out ":"
  out raw[3]
  memory::mark(pointer)
  memory::free()
  return 0
}"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "120:86:52:18");
    }

    #[test]
    fn raw_memory_tracks_identity_bytes_and_two_phase_release() {
        let raw_memory = compile_module_artifact(include_str!("../../../libraries/raw_memory.apl"))
            .expect("raw-memory module");
        let libraries = vec![NamedLibrary {
            name: "raw_memory".to_owned(),
            artifact: raw_memory,
        }];
        let source = r#"include >> raw_memory
AVInt std::main() {
  VTime pointer = memory::malloc(4)
  out memory::where(pointer, 1) > 0
  out ":"
  out memory::where(pointer, 2)
  out ":"
  memory::write(pointer, 1, std::bytes("AB"))
  out std::str(memory::read(pointer, 0, 4))
  out ":"
  memory::mark(pointer)
  out memory::free()
  out ":"
  out memory::where(pointer, 1) > 0
  VTime next = memory::malloc(1)
  out ":"
  out memory::where(next, 1) > memory::where(pointer, 1)
  memory::mark(next)
  memory::free()
  return 0
}"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "true:pointer:[0, 65, 66, 0]:1:true:true");

        let missing_include = r#"AVInt std::main() {
  VTime pointer = memory::malloc(1)
  return 0
}"#;
        let error =
            compile_linked_artifact_with_libraries(missing_include, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("include >> raw_memory"));

        let internal_bypass = r#"AVInt std::main() {
  VTime pointer = raw_malloc(1)
  return 0
}"#;
        let error =
            compile_linked_artifact_with_libraries(internal_bypass, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("intrinsics are not source-callable"));

        let qualified_internal_bypass = r#"AVInt std::main() {
  VTime pointer = std::raw_malloc(1)
  return 0
}"#;
        let error = compile_linked_artifact_with_libraries(qualified_internal_bypass, &libraries)
            .unwrap_err();
        assert!(format!("{error:?}").contains("intrinsics are not source-callable"));

        let invalid_abi = r#"include >> raw_memory
AVInt std::main() {
  VTime pointer = memory::load(1, 1, "r", "not-an-abi")
  return 0
}"#;
        let error = compile_linked_artifact_with_libraries(invalid_abi, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("List/NONE"));

        let excluded = r#"include >> raw_memory
exclude "malloc" << raw_memory
AVInt std::main() {
  VTime pointer = memory::malloc(1)
  return 0
}"#;
        assert!(compile_linked_artifact_with_libraries(excluded, &libraries).is_err());
    }

    #[test]
    fn raw_memory_attributes_close_scopes_in_the_agreed_order() {
        let raw_memory = compile_module_artifact(include_str!("../../../libraries/raw_memory.apl"))
            .expect("raw-memory module");
        let libraries = vec![NamedLibrary {
            name: "raw_memory".to_owned(),
            artifact: raw_memory,
        }];
        let source = r#"include >> raw_memory
@marked
@flee
func anys VTime temporary() {
  VTime pointer = memory::malloc(2)
  memory::write(pointer, 0, std::bytes("OK"))
  return 7
}
@collector
func anys VTime retained() {
  VTime pointer = memory::malloc(1)
  return pointer
}
AVInt std::main() {
  out temporary()
  out ":"
  out memory::free()
  out ":"
  VTime pointer = retained()
  memory::write(pointer, 0, std::bytes("A"))
  out std::str(memory::read(pointer, 0, 1))
  memory::mark(pointer)
  memory::free()
  return 0
}"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "7:0:[65]");

        let leak = r#"include >> raw_memory
@marked
func anys VTime forbidden_escape() {
  return memory::malloc(1)
}
AVInt std::main() {
  VTime pointer = forbidden_escape()
  return 0
}"#;
        let error = compile_linked_artifact_with_libraries(leak, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("cannot escape through return"));

        let missing_include = r#"@marked
func anys VTime scoped() {
  return 0
}
AVInt std::main() {
  return scoped()
}
"#;
        let error =
            compile_linked_artifact_with_libraries(missing_include, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("include >> raw_memory"));

        let reserved_name = r#"include >> raw_memory
func anys VTime aplraw.scope.n0() {
  return 0
}
AVInt std::main() {
  return 0
}
"#;
        let error = compile_linked_artifact_with_libraries(reserved_name, &libraries).unwrap_err();
        assert!(format!("{error:?}").contains("aplraw.* are reserved"));

        let invalid_attributed_main = r#"include >> raw_memory
@marked
AVInt std::main() {
  return "not-an-int"
}
"#;
        let error = compile_linked_artifact_with_libraries(invalid_attributed_main, &libraries)
            .unwrap_err();
        assert!(format!("{error:?}").contains("std::main must return AVInt"));

        let indirect_leak = r#"include >> raw_memory
func anys VTime allocate() {
  return memory::malloc(1)
}
@marked
func anys VTime forbidden_escape() {
  return allocate()
}
AVInt std::main() {
  VTime pointer = forbidden_escape()
  out memory::read(pointer, 0, 1)
  return 0
}"#;
        let artifact = compile_linked_artifact_with_libraries(indirect_leak, &libraries).unwrap();
        let error = run_linked_artifact(&artifact, vec![]).unwrap_err();
        assert!(format!("{error:?}").contains("is marked"));
    }

    #[test]
    fn raw_memory_loop_scope_spans_iterations_and_closes_on_flow_exit() {
        let raw_memory = compile_module_artifact(include_str!("../../../libraries/raw_memory.apl"))
            .expect("raw-memory module");
        let libraries = vec![NamedLibrary {
            name: "raw_memory".to_owned(),
            artifact: raw_memory,
        }];
        let source = r#"include >> raw_memory
func anys VTime early() {
  @marked
  @flee
  while (true) (1) {
    VTime temporary = memory::malloc(1)
    return 9
  }
  return 0
}
AVInt std::main() {
  AVInt count = 0
  @marked
  @flee
  while (count < 3) (5) {
    VTime temporary = memory::malloc(1)
    count += 1
    if count == 1 {
      continue
    }
    if count == 2 {
      break
    }
  }
  out count
  out ":"
  out early()
  out ":"
  out memory::free()
  @collector
  while (true) (1) {
    return 0
  }
  return 0
}"#;

        let artifact = compile_linked_artifact_with_libraries(source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "2:9:0");
    }

    #[test]
    fn raw_memory_call_uses_registered_address_and_explicit_signature() {
        let raw_memory = compile_module_artifact(include_str!("../../../libraries/raw_memory.apl"))
            .expect("raw-memory module");
        let libraries = vec![NamedLibrary {
            name: "raw_memory".to_owned(),
            artifact: raw_memory,
        }];
        let convention = if cfg!(windows) { "win64" } else { "sysv64" };
        let source = format!(
            r#"include >> raw_memory
AVInt std::main() {{
  VTime target = memory::load({}, 1, "rx", ["{}", ["Int", "Int"], "Int"])
  out memory::call(target, [20, 22])
  memory::mark(target)
  return 0
}}"#,
            raw_memory_test_add as *const () as usize as i64, convention
        );

        let artifact = compile_linked_artifact_with_libraries(&source, &libraries).unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "42");
    }

    #[test]
    fn precompiled_apl_module_extends_in_stages() {
        let base = compile_module_artifact(
            "AVInt module.base = 40\nfunc anys VTime module.add_one(anys VTime value) {\n  return value + 1\n}",
        )
        .unwrap();
        let extended = extend_module_artifact(
            &base,
            "List module.extra = [1]\nfunc anys VTime module.total() {\n  return module.add_one(module.base) + get(module.extra, 0)\n}",
        )
        .unwrap();
        assert!(extended.starts_with("APLMOD3:"));

        let artifact =
            compile_linked_artifact_with_precompiled_module(&extended, "out module.total()")
                .unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "42");
    }

    #[test]
    fn bootstrap_compiler_protocol_is_versioned_and_validated() {
        let artifact = "APLLINK3:payload:Привет\0";
        let encoded = format!(
            "{BOOTSTRAP_COMPILER_PROTOCOL}OK:{}:{artifact}",
            artifact.chars().count()
        );
        assert_eq!(parse_bootstrap_compiler_output(&encoded).unwrap(), artifact);

        let legacy = "APLLINK2:legacy";
        let encoded = format!(
            "{BOOTSTRAP_COMPILER_PROTOCOL}OK:{}:{legacy}",
            legacy.chars().count()
        );
        assert_eq!(parse_bootstrap_compiler_output(&encoded).unwrap(), legacy);

        let diagnostic = "declaration:\nожидалось =\0";
        let encoded = format!(
            "{BOOTSTRAP_COMPILER_PROTOCOL}FAIL:{}:{diagnostic}",
            diagnostic.chars().count()
        );
        let CompileError::Bootstrap(message) =
            parse_bootstrap_compiler_output(&encoded).unwrap_err()
        else {
            panic!("expected bootstrap protocol error");
        };
        assert_eq!(message, diagnostic);

        assert_eq!(
            parse_bootstrap_compiler_output("APLCOMP1:OAPLLINK2:legacy").unwrap(),
            "APLLINK2:legacy"
        );

        assert!(matches!(
            parse_bootstrap_compiler_output("APLCOMP1:Onot-an-artifact"),
            Err(CompileError::Bootstrap(_))
        ));
        assert!(matches!(
            parse_bootstrap_compiler_output("APLCOMP2:OK:20:APLLINK2:short"),
            Err(CompileError::Bootstrap(_))
        ));
        assert!(matches!(
            parse_bootstrap_compiler_output("APLCOMP2:OK:14:APLLINK2:shortx"),
            Err(CompileError::Bootstrap(_))
        ));
        assert!(matches!(
            parse_bootstrap_compiler_output("APLCOMP2:MAYBE:0:"),
            Err(CompileError::Bootstrap(_))
        ));
        assert!(matches!(
            parse_bootstrap_compiler_output("unknown"),
            Err(CompileError::Bootstrap(_))
        ));
    }

    #[test]
    fn bootstrap_compiler_driver_embeds_runtime_module_safely() {
        let encoded = "APLMOD3:line\nquote=\" slash=\\ tab=\t nul=\0";
        let driver = render_bootstrap_compiler_driver(encoded);
        let program = apl_parser::parse_program(&driver).unwrap();

        let Some(declaration) = program.statements.iter().find_map(|statement| {
            let apl_core::Statement::VariableDecl(declaration) = statement else {
                return None;
            };
            (declaration.name == "aplcompiler.runtime_module").then_some(declaration)
        }) else {
            panic!("expected embedded runtime module declaration");
        };
        assert_eq!(
            declaration.initial_value,
            apl_core::Expression::Literal(apl_core::Value::Str(encoded.to_owned()))
        );
        assert!(driver.contains(BOOTSTRAP_COMPILER_PROTOCOL));
        assert!(driver.contains(BOOTSTRAP_COMPILER_LIBRARY_REQUEST));
        assert!(driver.contains("bootstrap.linked_artifact_with_module_and_libraries_report"));
        assert!(!driver.contains(LEGACY_BOOTSTRAP_COMPILER_OK));
        assert!(!driver.contains(LEGACY_BOOTSTRAP_COMPILER_ERROR));
    }

    #[test]
    fn native_toolchain_protocol_and_driver_are_versioned() {
        let assembly = "# APLASM1 runtime-abi=1 target=x86_64-pc-windows-msvc\n\0";
        let encoded = format!(
            "{NATIVE_COMPILER_PROTOCOL}OK:{}:{assembly}",
            assembly.chars().count()
        );
        assert_eq!(parse_native_compiler_output(&encoded).unwrap(), assembly);

        let diagnostic = "bad source:\nexpected =\0";
        let encoded = format!(
            "{NATIVE_COMPILER_PROTOCOL}FAIL:{}:{diagnostic}",
            diagnostic.chars().count()
        );
        let CompileError::Bootstrap(message) = parse_native_compiler_output(&encoded).unwrap_err()
        else {
            panic!("expected native compiler diagnostic");
        };
        assert_eq!(message, diagnostic);

        for malformed in [
            "unknown",
            "APLNATIVE1:MAYBE:0:",
            "APLNATIVE1:OK:3:bad",
            "APLNATIVE1:OK:20:# APLASM1 short",
            "APLNATIVE1:FAIL:0:",
        ] {
            assert!(matches!(
                parse_native_compiler_output(malformed),
                Err(CompileError::Bootstrap(_))
            ));
        }

        let runtime_module = "APLMOD3:line\nquote=\" slash=\\ tab=\t nul=\0";
        let driver = render_native_toolchain_driver(runtime_module);
        apl_parser::parse_program(&driver).unwrap();
        assert!(driver.contains(NATIVE_COMPILER_PROTOCOL));
        assert!(driver.contains(NATIVE_COMPILER_REQUEST));
        assert!(driver.contains("native.lower_linked_artifact_report"));
        assert!(driver.contains("abi.lower_encoded_report"));
        assert!(driver.contains("assembly.emit_encoded_report"));
    }

    #[test]
    #[ignore = "expensive compiler-in-VM bootstrap gate"]
    fn bootstrap_compiler_artifact_compiles_inside_apl_vm() {
        let compiler = compile_bootstrap_compiler_artifact().unwrap();
        assert!(compiler.starts_with(LINKED_ARTIFACT_PROTOCOL));
        assert_eq!(
            inspect_linked_artifact(&compiler).unwrap(),
            "manifest APLMAN1\nbase\n"
        );

        let artifact = compile_linked_artifact_with_bootstrap_compiler(
            &compiler,
            "func anys VTime double(anys VTime value) {\n  return value * 2\n}\nout double(21)",
        )
        .unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "42");
        assert_eq!(
            inspect_linked_artifact(&artifact).unwrap(),
            "manifest APLMAN1\nbase\n"
        );

        let math = compile_module_artifact(
            "func anys VTime math.hidden(anys VTime value) {\n  return value + 1\n}\nfunc anys VTime math.answer() {\n  return math.hidden(41)\n}",
        )
        .unwrap();
        let libraries = vec![NamedLibrary {
            name: "math".to_owned(),
            artifact: math,
        }];
        let artifact = compile_linked_artifact_with_bootstrap_compiler_and_libraries(
            &compiler,
            "include >> math\nexclude \"hidden\" << math\nout math.answer()",
            &libraries,
        )
        .unwrap();
        let output = run_linked_artifact(&artifact, vec![]).unwrap();
        assert_eq!(output.stdout, "42");
        assert_eq!(
            inspect_linked_artifact(&artifact).unwrap(),
            "manifest APLMAN1\nbase\nmath\n  exclude math.hidden\n"
        );

        let CompileError::Bootstrap(message) =
            compile_linked_artifact_with_bootstrap_compiler(&compiler, "AVInt value 1")
                .unwrap_err()
        else {
            panic!("expected nested compiler diagnostic");
        };
        assert_eq!(message, "parse error at 1:13: declaration expects =");
    }

    #[test]
    #[ignore = "expensive native self-host toolchain gate"]
    fn native_toolchain_compiles_and_runs_a_host_executable() {
        if std::env::consts::ARCH != "x86_64" || (!cfg!(windows) && !cfg!(target_os = "linux")) {
            return;
        }
        let target = host_native_target().unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "apl_native_toolchain_{}_{}",
            std::process::id(),
            unique
        ));
        let toolchain_dir = directory.join("toolchain");
        let program_dir = directory.join("program");
        fs::create_dir_all(&directory).unwrap();

        let toolchain = build_native_toolchain_package(&toolchain_dir, target).unwrap();
        let built = Command::new("cargo")
            .arg("build")
            .arg("--manifest-path")
            .arg(&toolchain.manifest_path)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let toolchain_executable = toolchain_dir.join("target").join("debug").join(format!(
            "{}{}",
            toolchain.package_name,
            std::env::consts::EXE_SUFFIX
        ));

        let CompileError::Bootstrap(message) =
            compile_assembly_with_native_toolchain(&toolchain_executable, "AVInt value 1", target)
                .unwrap_err()
        else {
            panic!("expected native toolchain diagnostic");
        };
        assert_eq!(message, "parse error at 1:13: declaration expects =");

        let source_path = directory.join("answer.apl");
        fs::create_dir_all(directory.join("libraries")).unwrap();
        let math = compile_module_artifact(
            "func anys VTime math.hidden(anys VTime value) {\n  return value + 1\n}\nfunc anys VTime math.answer() {\n  return math.hidden(41)\n}",
        )
        .unwrap();
        fs::write(directory.join("libraries").join("math.aplmod"), math).unwrap();
        fs::write(
            &source_path,
            "include >> math\nexclude \"hidden\" << math\nAVInt cycle = 17\ncycle %= 5\nout 2 ** 3 ** 2\nout \":\"\nout cycle\nout \"\\n\"\nout math.answer()\nstop\n",
        )
        .unwrap();
        let program = build_native_executable_with_native_toolchain(
            &toolchain_executable,
            &source_path,
            &program_dir,
            target,
        )
        .unwrap();
        let built = Command::new("cargo")
            .arg("build")
            .arg("--manifest-path")
            .arg(&program.manifest_path)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let executable = program_dir.join("target").join("debug").join(format!(
            "{}{}",
            program.package_name,
            std::env::consts::EXE_SUFFIX
        ));
        let output = Command::new(executable).output().unwrap();
        let _ = fs::remove_dir_all(&directory);
        assert!(output.status.success());
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "512:2\n42");
    }

    #[test]
    fn generated_linked_main_embeds_portable_artifact() {
        let rendered = render_linked_main();

        assert!(rendered.contains("APL_LINKED_ARTIFACT"));
        assert!(rendered.contains("program.apllink"));
        assert!(rendered.contains("run_linked_artifact"));
        assert!(rendered.contains("stdin.is_terminal()"));
        assert!(!rendered.contains("run_ir_bytes"));
        assert!(!rendered.contains("parse_program"));
    }
}
