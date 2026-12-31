use std::{
    env, fs,
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    process::{self, ExitStatus},
    time::{SystemTime, UNIX_EPOCH},
};

fn contains_secret_visible_block(statements: &[apl_core::Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        apl_core::Statement::SecretVisibleBlock { .. }
        | apl_core::Statement::SecretVisibleIntBlock { .. } => true,
        apl_core::Statement::FunctionDecl(function) => contains_secret_visible_block(&function.body),
        apl_core::Statement::StationDecl(station) => station.fields.iter().any(|field|
            contains_secret_visible_block(std::slice::from_ref(field.declaration.as_ref()))),
        apl_core::Statement::ThreadDecl(thread) => {
            contains_secret_visible_block(&thread.fields)
                || contains_secret_visible_block(&thread.body)
        }
        apl_core::Statement::If(if_statement) => {
            contains_secret_visible_block(&if_statement.body)
                || if_statement.else_if_branches.iter().any(|branch| contains_secret_visible_block(&branch.body))
                || if_statement.else_body.as_deref().is_some_and(contains_secret_visible_block)
        }
        apl_core::Statement::While(while_statement) => {
            contains_secret_visible_block(&while_statement.body)
                || while_statement.limit_body.as_deref().is_some_and(contains_secret_visible_block)
                || while_statement.else_body.as_deref().is_some_and(contains_secret_visible_block)
        }
        apl_core::Statement::Match(match_statement) => {
            match_statement.cases.iter().any(|case| contains_secret_visible_block(&case.body))
                || match_statement.default_body.as_deref().is_some_and(contains_secret_visible_block)
        }
        apl_core::Statement::Pick(pick_statement) => contains_secret_visible_block(&pick_statement.body),
        _ => false,
    })
}

fn contains_custom_decorator_target(statements: &[apl_core::Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        apl_core::Statement::Decorated { names, target } => {
            names.iter().any(|name| !matches!(name.as_str(), "marked" | "collector" | "flee"))
                || contains_custom_decorator_target(std::slice::from_ref(target.as_ref()))
        }
        apl_core::Statement::DecoratorDecl { body, .. } => contains_custom_decorator_target(body),
        apl_core::Statement::FunctionDecl(function) => contains_custom_decorator_target(&function.body),
        apl_core::Statement::StationDecl(station) => station.fields.iter().any(|field|
            contains_custom_decorator_target(std::slice::from_ref(field.declaration.as_ref()))),
        apl_core::Statement::ThreadDecl(thread) => {
            contains_custom_decorator_target(&thread.fields)
                || contains_custom_decorator_target(&thread.body)
        }
        apl_core::Statement::If(if_statement) => {
            contains_custom_decorator_target(&if_statement.body)
                || if_statement.else_if_branches.iter().any(|branch| contains_custom_decorator_target(&branch.body))
                || if_statement.else_body.as_deref().is_some_and(contains_custom_decorator_target)
        }
        apl_core::Statement::While(while_statement) => {
            contains_custom_decorator_target(&while_statement.body)
                || while_statement.limit_body.as_deref().is_some_and(contains_custom_decorator_target)
                || while_statement.else_body.as_deref().is_some_and(contains_custom_decorator_target)
        }
        apl_core::Statement::Match(match_statement) => {
            match_statement.cases.iter().any(|case| contains_custom_decorator_target(&case.body))
                || match_statement.default_body.as_deref().is_some_and(contains_custom_decorator_target)
        }
        apl_core::Statement::Pick(pick_statement) => contains_custom_decorator_target(&pick_statement.body),
        _ => false,
    })
}

fn main() {
    let mut args = env::args().skip(1);
    let Some(mut command) = args.next() else {
        print_usage();
        process::exit(2);
    };
    if command == "--check" {
        command = "check".to_owned();
    }

    match command.as_str() {
        "version" | "--version" => {
            println!("APL compiler {}", env!("CARGO_PKG_VERSION"));
        }
        "check" | "run" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let input_arguments = if command == "run" {
                read_input_arguments(&mut args)
            } else {
                Vec::new()
            };
            let bound_input_arguments = if command == "run" {
                apl_compiler::normalize_input_arguments_with_apl(&input_arguments)
                    .unwrap_or_else(|error| exit_compile_error(&command, error))
            } else {
                apl_runtime::NumberedInputArguments::default()
            };

            let source = fs::read_to_string(&path).unwrap_or_else(|error| {
                eprintln!("failed to read `{path}`: {error}");
                process::exit(1);
            });

            // Portable `apl run` keeps the same logical resource names as a
            // native bundle.  The runtime reads this project root only for
            // `resource://...` URIs; ordinary filesystem paths are unchanged.
            if command == "run" {
                if let Some(root) = apl_compiler::project_root_for_source(Path::new(&path)) {
                    env::set_var("APL_RESOURCE_ROOT", root);
                }
            }

            let parsed_program = apl_parser::parse_program(&source).ok();
            if let Some(program) = parsed_program.as_ref() {
                if program.statements.iter().any(|statement| matches!(statement, apl_core::Statement::ThreadDecl(_))) {
                    let program = apl_compiler::prepare_thread_program_for_source(Path::new(&path), &source)
                        .unwrap_or_else(|error| {
                            exit_compile_error("thread compile", error);
                        });
                    if command == "check" {
                        apl_runtime::compile_thread_program(&program).unwrap_or_else(|error| {
                            exit_runtime_error("thread compile", error);
                        });
                        println!("ok: threaded program");
                    } else {
                        let input = read_input();
                        match apl_runtime::run_thread_program_report_with_numbered_arguments(
                            &program,
                            input,
                            bound_input_arguments.clone(),
                            2,
                        ) {
                            Ok(report) => print_thread_report(report),
                            Err(error) => exit_runtime_error("thread run", error),
                        }
                    }
                    return;
                }

                if contains_secret_visible_block(&program.statements) {
                    let checked = apl_compiler::checked_host_program_for_source(
                        Path::new(&path),
                        &source,
                    )
                    .unwrap_or_else(|error| {
                        exit_compile_error(&command, error);
                    });
                    if command == "check" {
                        println!("ok: host-runtime program");
                    } else {
                        let input = read_input();
                        match apl_runtime::run_program_with_numbered_arguments(
                            &checked,
                            input,
                            bound_input_arguments.clone(),
                        ) {
                            Ok(output) => print!("{}", output.stdout),
                            Err(error) => exit_runtime_error("runtime", error),
                        }
                    }
                    return;
                }
            }

            if command == "run"
                && io::stdin().is_terminal()
                && !parsed_program.as_ref().is_some_and(|program| {
                    contains_custom_decorator_target(&program.statements)
                })
            {
                let status =
                    run_native_interactive(&path, &bound_input_arguments).unwrap_or_else(|error| {
                        eprintln!("interactive run error: {error}");
                        process::exit(1);
                    });
                process::exit(status.code().unwrap_or(1));
            }

            let artifact =
                match apl_compiler::compile_linked_artifact_for_source(Path::new(&path), &source) {
                    Ok(artifact) => artifact,
                    Err(apl_compiler::CompileError::Runtime(
                        apl_runtime::RuntimeError::Failed(message),
                    ))
                    | Err(apl_compiler::CompileError::Bootstrap(message)) => {
                        if message == "invalid loaded image" {
                            let mut errors = apl_compiler::misspelled_declarations(&source);
                            errors.extend(apl_compiler::syntax_diagnostics(&source));
                            if !errors.is_empty() {
                                eprintln!("{}", errors.join("\n\n"));
                                process::exit(1);
                            }
                        }
                        eprintln!("{}", apl_compiler::render_source_diagnostic(&source, &message));
                        process::exit(1);
                    }
                    Err(apl_compiler::CompileError::Parse(error)) => {
                        let diagnostics = apl_compiler::syntax_diagnostics(&source);
                        if diagnostics.len() > 1 {
                            eprintln!("{}", diagnostics.join("\n\n"));
                            process::exit(1);
                        }
                        let message = format!("parse error at {}:{}: {}", error.line, error.column, error.message);
                        eprintln!("{}", apl_compiler::render_source_diagnostic(&source, &message));
                        process::exit(1);
                    }
                    Err(error) => exit_compile_error(&command, error),
                };

            if command == "check" {
                println!("ok: portable linked program");
            } else {
                let input = read_input();

                match apl_compiler::run_linked_artifact_with_numbered_arguments(
                    &artifact,
                    input,
                    apl_compiler::normalize_input_arguments_with_apl(&input_arguments)
                        .unwrap_or_else(|error| exit_compile_error("run-linked", error)),
                ) {
                    Ok(output) => print!("{}", output.stdout),
                    Err(error) => exit_compile_error(&command, error),
                }
            }
        }
        "emit" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_ir_path(&path));

            match apl_compiler::emit_ir_file(
                Path::new(&path),
                &output_path,
                apl_compiler::STANDARD_PRELUDE,
            ) {
                Ok(()) => println!("emitted: {}", output_path.display()),
                Err(error) => exit_compile_error("emit", error),
            }
        }
        "run-ir" => {
            let Some(path) = args.next() else {
                eprintln!("missing IR path");
                process::exit(2);
            };
            let bytes = fs::read(&path).unwrap_or_else(|error| {
                eprintln!("failed to read `{path}`: {error}");
                process::exit(1);
            });
            let input_arguments = read_input_arguments(&mut args);
            let bound_input_arguments = apl_compiler::normalize_input_arguments_with_apl(&input_arguments)
                .unwrap_or_else(|error| exit_compile_error("run-ir", error));
            let input = read_input();

            match apl_runtime::run_ir_bytes_report_with_numbered_arguments(&bytes, input, bound_input_arguments) {
                Ok(apl_runtime::IrRunReport::Ordinary(output)) => print!("{}", output.stdout),
                Ok(apl_runtime::IrRunReport::Threaded(report)) => print_thread_report(report),
                Err(apl_runtime::RuntimeError::Failed(message)) => {
                    eprintln!("APL fail: {message}");
                    process::exit(1);
                }
                Err(apl_runtime::RuntimeError::FailedWithCode { message, code }) => {
                    eprintln!("{message}");
                    process::exit(code);
                }
                Err(error) => exit_runtime_error("run-ir", error),
            }
        }
        "emit-linked" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_linked_path(&path));

            match apl_compiler::emit_linked_artifact_file(Path::new(&path), &output_path) {
                Ok(()) => println!("emitted linked artifact: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-linked", error),
            }
        }
        "emit-module" => {
            let Some(path) = args.next() else {
                eprintln!("missing module source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_module_path(&path));

            match apl_compiler::emit_module_artifact_file(Path::new(&path), &output_path) {
                Ok(()) => println!("emitted module artifact: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-module", error),
            }
        }
        "build-lib" => {
            let Some(path) = args.next() else {
                eprintln!("missing library source path");
                process::exit(2);
            };
            if Path::new(&path)
                .extension()
                .and_then(|value| value.to_str())
                != Some("apl")
            {
                eprintln!("build-lib source must use the `.apl` extension");
                process::exit(2);
            }
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| Path::new(&path).with_extension("aplmod"));
            if output_path.extension().and_then(|value| value.to_str()) != Some("aplmod") {
                eprintln!("build-lib output must use the `.aplmod` extension");
                process::exit(2);
            }
            if let Some(extra) = args.next() {
                eprintln!("unexpected build-lib argument `{extra}`");
                process::exit(2);
            }

            match apl_compiler::emit_module_artifact_file(Path::new(&path), &output_path) {
                Ok(()) => println!("built library: {}", output_path.display()),
                Err(error) => exit_compile_error("build-lib", error),
            }
        }
        "emit-standard-module" => {
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("build").join("standard.aplmod"));

            match apl_compiler::emit_standard_module_artifact_file(&output_path) {
                Ok(()) => println!("emitted standard module: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-standard-module", error),
            }
        }
        "emit-bootstrap-compiler" => {
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("build").join("bootstrap_compiler.apllink"));

            match apl_compiler::emit_bootstrap_compiler_artifact_file(&output_path) {
                Ok(()) => println!("emitted bootstrap compiler: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-bootstrap-compiler", error),
            }
        }
        "extend-module" => {
            let Some(module_path) = args.next() else {
                eprintln!("missing module artifact path");
                process::exit(2);
            };
            let Some(source_path) = args.next() else {
                eprintln!("missing module source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_module_path(&source_path));

            match apl_compiler::emit_extended_module_artifact_file(
                Path::new(&module_path),
                Path::new(&source_path),
                &output_path,
            ) {
                Ok(()) => println!("emitted module artifact: {}", output_path.display()),
                Err(error) => exit_compile_error("extend-module", error),
            }
        }
        "emit-linked-module" => {
            let Some(module_path) = args.next() else {
                eprintln!("missing module artifact path");
                process::exit(2);
            };
            let Some(source_path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_linked_path(&source_path));

            match apl_compiler::emit_linked_artifact_with_module_file(
                Path::new(&module_path),
                Path::new(&source_path),
                &output_path,
            ) {
                Ok(()) => println!("emitted linked artifact: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-linked-module", error),
            }
        }
        "emit-linked-bootstrap" => {
            let Some(compiler_path) = args.next() else {
                eprintln!("missing bootstrap compiler artifact path");
                process::exit(2);
            };
            let Some(source_path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_linked_path(&source_path));

            match apl_compiler::emit_linked_artifact_with_bootstrap_compiler_file(
                Path::new(&compiler_path),
                Path::new(&source_path),
                &output_path,
            ) {
                Ok(()) => println!(
                    "emitted linked artifact through bootstrap compiler: {}",
                    output_path.display()
                ),
                Err(error) => exit_compile_error("emit-linked-bootstrap", error),
            }
        }
        "emit-linked-native-bootstrap" => {
            let Some(compiler_path) = args.next() else {
                eprintln!("missing native bootstrap compiler executable path");
                process::exit(2);
            };
            let Some(source_path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_linked_path(&source_path));

            match apl_compiler::emit_linked_artifact_with_native_compiler_file(
                Path::new(&compiler_path),
                Path::new(&source_path),
                &output_path,
            ) {
                Ok(()) => println!(
                    "emitted linked artifact through native bootstrap compiler: {}",
                    output_path.display()
                ),
                Err(error) => exit_compile_error("emit-linked-native-bootstrap", error),
            }
        }
        "run-linked" => {
            let Some(path) = args.next() else {
                eprintln!("missing linked artifact path");
                process::exit(2);
            };
            let artifact = fs::read_to_string(&path).unwrap_or_else(|error| {
                eprintln!("failed to read `{path}`: {error}");
                process::exit(1);
            });
            let input_arguments = read_input_arguments(&mut args);
            let bound_input_arguments =
                apl_compiler::normalize_input_arguments_with_apl(&input_arguments)
                    .unwrap_or_else(|error| exit_compile_error("run-linked", error));
            let input = read_input();

            match apl_compiler::run_linked_artifact_with_numbered_arguments(
                &artifact,
                input,
                bound_input_arguments,
            ) {
                Ok(output) => print!("{}", output.stdout),
                Err(error) => exit_compile_error("run-linked", error),
            }
        }
        "inspect-linked" => {
            let Some(path) = args.next() else {
                eprintln!("missing linked artifact path");
                process::exit(2);
            };
            let artifact = fs::read_to_string(&path).unwrap_or_else(|error| {
                eprintln!("failed to read `{path}`: {error}");
                process::exit(1);
            });

            match apl_compiler::inspect_linked_artifact(&artifact) {
                Ok(manifest) => print!("{manifest}"),
                Err(error) => exit_compile_error("inspect-linked", error),
            }
        }
        "emit-native-ir" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_native_ir_path(&path));

            match apl_compiler::emit_native_ir_file(Path::new(&path), &output_path) {
                Ok(()) => println!("emitted native low IR: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-native-ir", error),
            }
        }
        "inspect-native-ir" => {
            let Some(path) = args.next() else {
                eprintln!("missing native low IR path");
                process::exit(2);
            };
            let artifact = fs::read_to_string(&path).unwrap_or_else(|error| {
                eprintln!("failed to read `{path}`: {error}");
                process::exit(1);
            });

            match apl_compiler::inspect_native_ir(&artifact) {
                Ok(description) => print!("{description}"),
                Err(error) => exit_compile_error("inspect-native-ir", error),
            }
        }
        "emit-native-abi" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let Some(target) = args.next() else {
                eprintln!("missing native target");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_native_abi_path(&path));

            match apl_compiler::emit_native_abi_file(Path::new(&path), &target, &output_path) {
                Ok(()) => println!("emitted native ABI: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-native-abi", error),
            }
        }
        "inspect-native-abi" => {
            let Some(path) = args.next() else {
                eprintln!("missing native ABI path");
                process::exit(2);
            };
            let artifact = fs::read_to_string(&path).unwrap_or_else(|error| {
                eprintln!("failed to read `{path}`: {error}");
                process::exit(1);
            });

            match apl_compiler::inspect_native_abi(&artifact) {
                Ok(description) => print!("{description}"),
                Err(error) => exit_compile_error("inspect-native-abi", error),
            }
        }
        "emit-assembly" | "emit-asm" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let Some(target) = args.next() else {
                eprintln!("missing native target");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_assembly_path(&path));

            match apl_compiler::emit_assembly_file(Path::new(&path), &target, &output_path) {
                Ok(()) => println!("emitted assembly: {}", output_path.display()),
                Err(error) => exit_compile_error("emit-assembly", error),
            }
        }
        "emit-assembly-native" => {
            let Some(compiler_path) = args.next() else {
                eprintln!("missing native toolchain executable path");
                process::exit(2);
            };
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let Some(target) = args.next() else {
                eprintln!("missing native target");
                process::exit(2);
            };
            let output_path = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_assembly_path(&path));

            match apl_compiler::emit_assembly_with_native_toolchain_file(
                Path::new(&compiler_path),
                Path::new(&path),
                &target,
                &output_path,
            ) {
                Ok(()) => println!(
                    "emitted assembly through native APL toolchain: {}",
                    output_path.display()
                ),
                Err(error) => exit_compile_error("emit-assembly-native", error),
            }
        }
        "build-native" | "compile-native" | "compile-native-release"
        | "compile-auto" | "compile-auto-release" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_native_build_dir(&path));
            let target = match args.next() {
                Some(target) => target,
                None => apl_compiler::host_native_target()
                    .unwrap_or_else(|error| exit_compile_error("build-native", error))
                    .to_owned(),
            };

            if (command == "compile-native" || command == "compile-native-release"
                || command == "compile-auto" || command == "compile-auto-release")
                && target != apl_compiler::host_native_target().unwrap_or("")
            {
                eprintln!("{command} target `{target}` does not match this host");
                process::exit(2);
            }

            if command == "compile-auto" || command == "compile-auto-release" {
                let source = fs::read_to_string(&path).unwrap_or_else(|error| {
                    eprintln!("failed to read `{path}`: {error}");
                    process::exit(1);
                });
                let program = apl_parser::parse_program(&source)
                    .unwrap_or_else(|error| exit_compile_error("compile-auto", error.into()));
                if contains_custom_decorator_target(&program.statements) {
                    let output = apl_compiler::build_linked_executable_package(
                        Path::new(&path), &output_dir,
                    ).unwrap_or_else(|error| exit_compile_error("compile-auto", error));
                    println!("program requires linked host runtime backend (custom decorators)");
                    compile_generated_package_with_profile(
                        &output.package_name, &output.package_dir, &output.manifest_path,
                        command == "compile-auto-release",
                    );
                    return;
                }
                if contains_secret_visible_block(&program.statements)
                    || program.statements.iter().any(|statement| matches!(statement, apl_core::Statement::ThreadDecl(_))) {
                    let output = apl_compiler::build_executable_package(
                        Path::new(&path), &output_dir, apl_compiler::STANDARD_PRELUDE,
                    ).unwrap_or_else(|error| exit_compile_error("compile-auto", error));
                    println!("program requires host runtime backend (threads or secret projection)");
                    compile_generated_package_with_profile(
                        &output.package_name, &output.package_dir, &output.manifest_path,
                        command == "compile-auto-release",
                    );
                    return;
                }
            }

            if command != "compile-auto" && command != "compile-auto-release" {
                let source = fs::read_to_string(&path).unwrap_or_else(|error| {
                    eprintln!("failed to read `{path}`: {error}");
                    process::exit(1);
                });
                if let Ok(program) = apl_parser::parse_program(&source) {
                    if contains_custom_decorator_target(&program.statements) {
                        let host_target = apl_compiler::host_native_target()
                            .unwrap_or_else(|error| exit_compile_error(&command, error));
                        if target != host_target {
                            eprintln!("custom decorators require the linked host-runtime backend; target `{target}` does not match host `{host_target}`");
                            process::exit(2);
                        }
                        let output = apl_compiler::build_linked_executable_package(
                            Path::new(&path), &output_dir,
                        ).unwrap_or_else(|error| exit_compile_error(&command, error));
                        println!("generated linked host-runtime package for custom decorators: {}", output.package_dir.display());
                        println!("manifest: {}", output.manifest_path.display());
                        if command == "build-native" {
                            println!("build with: cargo build --manifest-path {}", output.manifest_path.display());
                        } else {
                            compile_generated_package_with_profile(
                                &output.package_name,
                                &output.package_dir,
                                &output.manifest_path,
                                command == "compile-native-release",
                            );
                        }
                        return;
                    }
                }
            }

            match apl_compiler::build_native_executable_package(
                Path::new(&path),
                &output_dir,
                &target,
            ) {
                Ok(output) => finish_native_build(
                    output,
                    command != "build-native",
                    command == "compile-native-release" || command == "compile-auto-release",
                ),
                Err(error) => exit_compile_error("build-native", error),
            }
        }
        "build-native-linked" | "compile-native-linked" => {
            let Some(path) = args.next() else {
                eprintln!("missing linked artifact path");
                process::exit(2);
            };
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_native_build_dir(&path));
            let target = native_target(args.next(), "build-native-linked");
            ensure_host_target_for_compile(&command, "compile-native-linked", &target);

            match apl_compiler::build_native_linked_executable_package(
                Path::new(&path),
                &output_dir,
                &target,
            ) {
                Ok(output) => finish_native_build(output, command == "compile-native-linked", false),
                Err(error) => exit_compile_error("build-native-linked", error),
            }
        }
        "build-native-bootstrap" | "compile-native-bootstrap" => {
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("build").join("native_bootstrap_compiler"));
            let target = native_target(args.next(), "build-native-bootstrap");
            ensure_host_target_for_compile(&command, "compile-native-bootstrap", &target);

            match apl_compiler::build_native_bootstrap_compiler_package(&output_dir, &target) {
                Ok(output) => finish_native_build(output, command == "compile-native-bootstrap", false),
                Err(error) => exit_compile_error("build-native-bootstrap", error),
            }
        }
        "build-native-toolchain" | "compile-native-toolchain" => {
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("build").join("native_toolchain"));
            let target = native_target(args.next(), "build-native-toolchain");
            ensure_host_target_for_compile(&command, "compile-native-toolchain", &target);

            match apl_compiler::build_native_toolchain_package(&output_dir, &target) {
                Ok(output) => finish_native_build(output, command == "compile-native-toolchain", false),
                Err(error) => exit_compile_error("build-native-toolchain", error),
            }
        }
        "build-native-toolchain-selfhost" | "compile-native-toolchain-selfhost" => {
            let Some(compiler_path) = args.next() else {
                eprintln!("missing seed native toolchain executable path");
                process::exit(2);
            };
            let Some(driver_path) = args.next() else {
                eprintln!("missing native toolchain driver source path");
                process::exit(2);
            };
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("build").join("native_toolchain_selfhost"));
            let target = native_target(args.next(), "build-native-toolchain-selfhost");
            ensure_host_target_for_compile(&command, "compile-native-toolchain-selfhost", &target);

            match apl_compiler::build_native_toolchain_with_native_toolchain(
                Path::new(&compiler_path),
                Path::new(&driver_path),
                &output_dir,
                &target,
            ) {
                Ok(output) => finish_native_build(
                    output,
                    command == "compile-native-toolchain-selfhost",
                    false,
                ),
                Err(error) => exit_compile_error("build-native-toolchain-selfhost", error),
            }
        }
        "build-native-selfhost" | "compile-native-selfhost" => {
            let Some(compiler_path) = args.next() else {
                eprintln!("missing native toolchain executable path");
                process::exit(2);
            };
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_native_build_dir(&path));
            let target = native_target(args.next(), "build-native-selfhost");
            ensure_host_target_for_compile(&command, "compile-native-selfhost", &target);

            match apl_compiler::build_native_executable_with_native_toolchain(
                Path::new(&compiler_path),
                Path::new(&path),
                &output_dir,
                &target,
            ) {
                Ok(output) => finish_native_build(output, command == "compile-native-selfhost", false),
                Err(error) => exit_compile_error("build-native-selfhost", error),
            }
        }
        "build" | "compile" | "build-linked" | "compile-linked" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_build_dir(&path));

            let is_host_program = matches!(command.as_str(), "build" | "compile")
                && fs::read_to_string(&path).ok()
                    .and_then(|source| apl_parser::parse_program(&source).ok())
                    .is_some_and(|program| contains_secret_visible_block(&program.statements)
                        || program.statements.iter().any(|statement| matches!(statement, apl_core::Statement::ThreadDecl(_))));
            if is_host_program {
                match apl_compiler::build_executable_package(
                    Path::new(&path), &output_dir, apl_compiler::STANDARD_PRELUDE,
                ) {
                    Ok(output) => {
                        println!("generated host-runtime package: {}", output.package_dir.display());
                        println!("manifest: {}", output.manifest_path.display());
                        println!("artifact: {}", output.ir_path.display());
                        if command == "compile" {
                            compile_generated_package(&output.package_name, &output.package_dir, &output.manifest_path);
                        } else {
                            println!("build with: cargo build --manifest-path {}", output.manifest_path.display());
                        }
                    }
                    Err(error) => exit_compile_error("build", error),
                }
                return;
            }

            match apl_compiler::build_linked_executable_package(Path::new(&path), &output_dir) {
                Ok(output) => {
                    println!("generated: {}", output.package_dir.display());
                    println!("manifest: {}", output.manifest_path.display());
                    println!("artifact: {}", output.artifact_path.display());
                    println!("source: {}", output.source_path.display());
                    if command == "compile" || command == "compile-linked" {
                        compile_generated_package(
                            &output.package_name,
                            &output.package_dir,
                            &output.manifest_path,
                        );
                    } else {
                        println!(
                            "build with: cargo build --manifest-path {}",
                            output.manifest_path.display()
                        );
                    }
                }
                Err(error) => exit_compile_error("build-linked", error),
            }
        }
        "build-host" | "compile-host" => {
            let Some(path) = args.next() else {
                eprintln!("missing source path");
                process::exit(2);
            };
            let output_dir = args
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(|| default_build_dir(&path));

            match apl_compiler::build_executable_package(
                Path::new(&path),
                &output_dir,
                apl_compiler::STANDARD_PRELUDE,
            ) {
                Ok(output) => {
                    println!("generated: {}", output.package_dir.display());
                    println!("manifest: {}", output.manifest_path.display());
                    println!("source: {}", output.source_path.display());
                    if command == "compile-host" {
                        compile_generated_package(
                            &output.package_name,
                            &output.package_dir,
                            &output.manifest_path,
                        );
                    } else {
                        println!(
                            "build with: cargo build --manifest-path {}",
                            output.manifest_path.display()
                        );
                    }
                }
                Err(error) => exit_compile_error("build-host", error),
            }
        }
        _ => {
            eprintln!("unknown command `{command}`");
            print_usage();
            process::exit(2);
        }
    }
}

fn read_input() -> Vec<String> {
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Vec::new();
    }

    let mut input = String::new();
    let _ = stdin.read_to_string(&mut input);
    input.lines().map(str::to_owned).collect()
}

struct TemporaryBuildDirectory(PathBuf);

impl Drop for TemporaryBuildDirectory {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!(
                "failed to remove temporary native build directory `{}`: {error}",
                self.0.display()
            );
        }
    }
}

const NATIVE_ARGUMENTS_FRAME_PROTOCOL: &str = "APLARGS2:";
const NATIVE_ARGUMENTS_FRAME_ENV: &str = "APL_INPUT_ARGUMENTS_FRAME";

fn encode_native_input_arguments(arguments: &apl_runtime::NumberedInputArguments) -> String {
    let numbered = arguments.iter().collect::<Vec<_>>();
    let named = arguments.iter_named().collect::<Vec<_>>();
    let mut frame = format!(
        "{NATIVE_ARGUMENTS_FRAME_PROTOCOL}{}:",
        numbered.len() + named.len()
    );

    for (slot, value) in numbered {
        frame.push_str("N:");
        frame.push_str(&slot.to_string());
        frame.push(':');
        frame.push_str(&value.chars().count().to_string());
        frame.push(':');
        frame.push_str(value);
    }
    for (name, value) in named {
        frame.push_str("S:");
        frame.push_str(&name.chars().count().to_string());
        frame.push(':');
        frame.push_str(name);
        frame.push_str(&value.chars().count().to_string());
        frame.push(':');
        frame.push_str(value);
    }
    frame
}

fn run_native_interactive(
    path: &str,
    input_arguments: &apl_runtime::NumberedInputArguments,
) -> Result<ExitStatus, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock error: {error}"))?
        .as_nanos();
    let build_directory =
        env::temp_dir().join(format!("apl-interactive-{}-{timestamp}", process::id()));
    fs::create_dir(&build_directory).map_err(|error| {
        format!(
            "could not create temporary build directory `{}`: {error}",
            build_directory.display()
        )
    })?;
    let _cleanup = TemporaryBuildDirectory(build_directory.clone());
    let target = apl_compiler::host_native_target().map_err(|error| format!("{error:?}"))?;
    let output =
        apl_compiler::build_native_executable_package(Path::new(path), &build_directory, target)
            .map_err(|error| format!("{error:?}"))?;
    let cargo_target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::temp_dir()
                .join("apl-interactive-target")
                .join(&output.package_name)
        });
    let cargo_target = if cargo_target.is_absolute() {
        cargo_target
    } else {
        output.package_dir.join(cargo_target)
    };
    let manifest = output
        .manifest_path
        .canonicalize()
        .map_err(|error| format!("could not resolve generated manifest path: {error}"))?;
    let build_status = process::Command::new("cargo")
        .arg("build")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(manifest)
        .env("CARGO_TARGET_DIR", &cargo_target)
        .current_dir(&output.package_dir)
        .status()
        .map_err(|error| format!("could not invoke Cargo for native build: {error}"))?;
    if !build_status.success() {
        return Err(format!(
            "native build failed with exit code {}",
            build_status.code().unwrap_or(1)
        ));
    }

    let executable = cargo_target.join("debug").join(format!(
        "{}{}",
        output.package_name,
        env::consts::EXE_SUFFIX
    ));
    process::Command::new(&executable)
        .env(
            NATIVE_ARGUMENTS_FRAME_ENV,
            encode_native_input_arguments(input_arguments),
        )
        .current_dir(env::current_dir().map_err(|error| error.to_string())?)
        .status()
        .map_err(|error| format!("could not start `{}`: {error}", executable.display()))
}

fn read_input_arguments(args: &mut impl Iterator<Item = String>) -> Vec<String> {
    let Some(separator) = args.next() else {
        return Vec::new();
    };
    if separator != "--" {
        eprintln!("expected `--` before input arguments, got `{separator}`");
        process::exit(2);
    }
    // Keep raw flag/value pairs intact.  The APL launch layer owns input
    // binding policy; the CLI only recognizes the `--` transport separator.
    args.collect::<Vec<_>>()
}

fn print_thread_report(report: apl_runtime::ThreadRunReport) {
    print!("{}", report.output.stdout);
    io::stdout().flush().unwrap_or_else(|error| {
        eprintln!("failed to write train output: {error}");
        process::exit(1);
    });
    for error in &report.errors {
        eprintln!("train error: {error}");
    }
    if !report.parked.is_empty() {
        eprintln!("parked trains: {}", report.waits.join(", "));
    }
    if !report.errors.is_empty() || !report.parked.is_empty() {
        process::exit(1);
    }
}

fn print_usage() {
    eprintln!(
        "usage: apl --check <file>\n       apl build-lib <source.apl> [output.aplmod]\n       apl <check|run|emit|run-ir|emit-module|emit-standard-module|emit-bootstrap-compiler|extend-module|emit-linked|emit-linked-module|emit-linked-bootstrap|emit-linked-native-bootstrap|run-linked|inspect-linked|emit-native-ir|inspect-native-ir|emit-assembly|emit-assembly-native|build-native|compile-native|compile-native-release|compile-auto|compile-auto-release|build-native-linked|compile-native-linked|build-native-bootstrap|compile-native-bootstrap|build-native-toolchain|compile-native-toolchain|build-native-toolchain-selfhost|compile-native-toolchain-selfhost|build-native-selfhost|compile-native-selfhost|build|compile|build-linked|compile-linked|build-host|compile-host> <file> [-- -1 value -2 value ...]"
    );
}

fn default_build_dir(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("program");
    PathBuf::from("build").join(stem)
}

fn default_native_build_dir(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("program");
    PathBuf::from("build").join(format!("{stem}_native"))
}

fn default_ir_path(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("program");
    PathBuf::from("build").join(format!("{stem}.aplc"))
}

fn default_linked_path(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("program");
    PathBuf::from("build").join(format!("{stem}.apllink"))
}

fn default_native_ir_path(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("program");
    PathBuf::from("build").join(format!("{stem}.apllow"))
}

fn default_native_abi_path(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("program");
    PathBuf::from("build").join(format!("{stem}.aplabi"))
}

fn default_assembly_path(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("program");
    PathBuf::from("build").join(format!("{stem}.s"))
}

fn default_module_path(path: &str) -> PathBuf {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("module");
    PathBuf::from("build").join(format!("{stem}.aplmod"))
}

fn exit_runtime_error(verb: &str, error: apl_runtime::RuntimeError) -> ! {
    match error {
        apl_runtime::RuntimeError::Message(message) => {
            eprintln!("{verb} error: {message}");
            process::exit(1);
        }
        apl_runtime::RuntimeError::Failed(message) => {
            eprintln!("{verb} APL fail: {message}");
            process::exit(1);
        }
        apl_runtime::RuntimeError::FailedWithCode { message, code } => {
            eprintln!("{message}");
            process::exit(code);
        }
    }
}

fn exit_compile_error(verb: &str, error: apl_compiler::CompileError) -> ! {
    match error {
        apl_compiler::CompileError::Io(error) => eprintln!("{verb} io error: {error}"),
        apl_compiler::CompileError::Ir(error) => eprintln!("{verb} IR error: {error:?}"),
        apl_compiler::CompileError::Parse(error) => {
            eprintln!(
                "{verb} parse error at {}:{}: {}",
                error.line, error.column, error.message
            )
        }
        apl_compiler::CompileError::Check(error) => eprintln!("{verb} semantic error: {error:?}"),
        apl_compiler::CompileError::Runtime(apl_runtime::RuntimeError::Failed(message)) => {
            eprintln!("{verb} APL fail: {message}")
        }
        apl_compiler::CompileError::Runtime(apl_runtime::RuntimeError::FailedWithCode {
            message,
            code,
        }) => {
            eprintln!("{message}");
            process::exit(code);
        }
        apl_compiler::CompileError::Runtime(apl_runtime::RuntimeError::Message(message)) => {
            eprintln!("{verb} error: {message}")
        }
        apl_compiler::CompileError::Bootstrap(message) => {
            eprintln!("{verb} bootstrap error: {message}")
        }
        apl_compiler::CompileError::LibraryNotFound { name, searched } => {
            let searched = searched
                .iter()
                .map(|path| format!("`{}`", path.display()))
                .collect::<Vec<_>>()
                .join(", ");
            eprintln!("{verb} library `{name}` not found; searched {searched}")
        }
    }
    process::exit(1);
}

fn native_target(requested: Option<String>, verb: &str) -> String {
    requested.unwrap_or_else(|| {
        apl_compiler::host_native_target()
            .unwrap_or_else(|error| exit_compile_error(verb, error))
            .to_owned()
    })
}

fn ensure_host_target_for_compile(command: &str, compile_command: &str, target: &str) {
    if command == compile_command && target != apl_compiler::host_native_target().unwrap_or("") {
        eprintln!("{compile_command} target `{target}` does not match this host");
        process::exit(2);
    }
}

fn finish_native_build(output: apl_compiler::NativeBuildOutput, compile: bool, release: bool) {
    println!("generated native package: {}", output.package_dir.display());
    println!("target: {}", output.target);
    println!("assembly: {}", output.assembly_path.display());
    println!("manifest: {}", output.manifest_path.display());
    if compile {
        compile_generated_package_with_profile_for_target(
            &output.package_name,
            &output.package_dir,
            &output.manifest_path,
            release,
            &output.target,
        );
    } else {
        println!(
            "build with: cargo build --manifest-path {}",
            output.manifest_path.display()
        );
    }
}

fn compile_generated_package(package_name: &str, package_dir: &Path, manifest_path: &Path) {
    compile_generated_package_with_profile(package_name, package_dir, manifest_path, false);
}

fn compile_generated_package_with_profile(
    package_name: &str,
    package_dir: &Path,
    manifest_path: &Path,
    release: bool,
) {
    compile_generated_package_with_profile_for_target(
        package_name,
        package_dir,
        manifest_path,
        release,
        "",
    );
}

fn compile_generated_package_with_profile_for_target(
    package_name: &str,
    package_dir: &Path,
    manifest_path: &Path,
    release: bool,
    target: &str,
) {
    let manifest_path = manifest_path
        .canonicalize()
        .unwrap_or_else(|_| manifest_path.to_path_buf());
    let target_dir = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            manifest_path
                .parent()
                .expect("manifest has a parent")
                .join("target")
        });
    let target_dir = if target_dir.is_absolute() {
        target_dir
    } else {
        package_dir.join(target_dir)
    };
    let mut command = process::Command::new("cargo");
    command.arg("build").arg("--offline");
    if !target.is_empty() {
        command.arg("--target").arg(target);
    }
    if release {
        command.arg("--release");
    }
    let status = command
        .arg("--manifest-path")
        .arg(&manifest_path)
        .env("CARGO_TARGET_DIR", &target_dir)
        .current_dir(package_dir)
        .status()
        .unwrap_or_else(|error| {
            eprintln!("failed to invoke cargo build: {error}");
            process::exit(1);
        });

    if !status.success() {
        process::exit(status.code().unwrap_or(1));
    }

    let executable_suffix = if target.contains("windows") || (target.is_empty() && cfg!(windows)) {
        ".exe"
    } else {
        ""
    };
    let executable_name = format!("{package_name}{executable_suffix}");
    let profile_dir = if release { "release" } else { "debug" };
    let executable_path = if target.is_empty() {
        target_dir.join(profile_dir).join(&executable_name)
    } else {
        target_dir.join(target).join(profile_dir).join(&executable_name)
    };

    // Keep a package-local copy as well.  Portable tools such as `abs` resolve
    // the generated executable relative to the generated package directory,
    // while developers may set CARGO_TARGET_DIR to a shared global cache.
    // Staging the same artifact locally preserves both workflows.
    let package_root = package_dir
        .canonicalize()
        .unwrap_or_else(|_| package_dir.to_path_buf());
    let package_target_dir = package_root.join("target");
    let package_executable_path = if target.is_empty() {
        package_target_dir.join(profile_dir).join(&executable_name)
    } else {
        package_target_dir
            .join(target)
            .join(profile_dir)
            .join(&executable_name)
    };
    if executable_path != package_executable_path {
        if let Some(parent) = package_executable_path.parent() {
            if let Err(error) = fs::create_dir_all(parent) {
                eprintln!(
                    "failed to stage native executable directory `{}`: {error}",
                    parent.display()
                );
                process::exit(1);
            }
        }
        if let Err(error) = fs::copy(&executable_path, &package_executable_path) {
            eprintln!(
                "failed to stage native executable `{}` -> `{}`: {error}",
                executable_path.display(),
                package_executable_path.display()
            );
            process::exit(1);
        }
    }

    // Keep the conventional package-local `target/<profile>` spelling as a
    // compatibility alias.  Cargo's explicit cross-target layout uses
    // `target/<triple>/<profile>`, while older APL tooling and examples use
    // the host-only path.  Both point to the same freshly linked executable.
    if !target.is_empty() {
        let compatibility_path = package_root
            .join("target")
            .join(profile_dir)
            .join(&executable_name);
        if compatibility_path != package_executable_path {
            if let Some(parent) = compatibility_path.parent() {
                if let Err(error) = fs::create_dir_all(parent) {
                    eprintln!(
                        "failed to stage native compatibility directory `{}`: {error}",
                        parent.display()
                    );
                    process::exit(1);
                }
            }
            if let Err(error) = fs::copy(&executable_path, &compatibility_path) {
                eprintln!(
                    "failed to stage native compatibility executable `{}` -> `{}`: {error}",
                    executable_path.display(),
                    compatibility_path.display()
                );
                process::exit(1);
            }
        }

        // When callers explicitly set CARGO_TARGET_DIR to a shared or
        // project-level directory, keep the same host-only compatibility
        // spelling there as well.  Cargo's cross-target output remains under
        // `<target-dir>/<triple>/<profile>`, while older callers commonly
        // resolve `<target-dir>/<profile>/<binary>`.
        let external_compatibility_path = target_dir.join(profile_dir).join(&executable_name);
        if external_compatibility_path != executable_path
            && external_compatibility_path != package_executable_path
            && external_compatibility_path != compatibility_path
        {
            if let Some(parent) = external_compatibility_path.parent() {
                if let Err(error) = fs::create_dir_all(parent) {
                    eprintln!(
                        "failed to stage external compatibility directory `{}`: {error}",
                        parent.display()
                    );
                    process::exit(1);
                }
            }
            if let Err(error) = fs::copy(&executable_path, &external_compatibility_path) {
                eprintln!(
                    "failed to stage external compatibility executable `{}` -> `{}`: {error}",
                    executable_path.display(),
                    external_compatibility_path.display()
                );
                process::exit(1);
            }
        }
    }
    println!("executable: {}", executable_path.display());
}
