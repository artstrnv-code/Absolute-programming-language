use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub statements: Vec<Statement>,
}

impl Program {
    pub fn new(statements: Vec<Statement>) -> Self {
        Self { statements }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Include(String),
    Exclude {
        symbol: String,
        library: String,
    },
    UsingNamespace(String),
    NoConflicts(Vec<String>),
    VariableDecl(VariableDecl),
    InferredDecl { name: String, initial_value: Expression },
    ListDecl(ListDecl),
    DictDecl(DictDecl),
    SetDictElement {
        dict_name: String,
        key: Expression,
        value: Expression,
    },
    VTimeDecl(VTimeDecl),
    FunctionDecl(FunctionDecl),
    DecoratorDecl {
        name: String,
        body: Vec<Statement>,
    },
    Decorated {
        names: Vec<String>,
        target: Box<Statement>,
    },
    StationDecl(StationDecl),
    ThreadDecl(ThreadDecl),
    /// A controlled public projection of an ASV value.  The parser accepts
    /// only the `secret::AUTO_VISIBLE_FLAG(value) { ... }` spelling; the
    /// checker/runtime enforce the red-zone restrictions on its body.
    SecretVisibleBlock {
        source: Expression,
        body: Vec<Statement>,
    },
    /// An integer projection with compile-time bounds. Only public values
    /// selected by control flow may leave the red zone.
    SecretVisibleIntBlock {
        source: Expression,
        min: Expression,
        max: Expression,
        body: Vec<Statement>,
    },
    /// A branch inside a secret red zone whose conditions and bodies are
    /// evaluated in a fixed order, independent of the selected path.
    TimedIf(IfStatement),
    Go { destination: String, guard: Option<Expression> },
    Assignment(Assignment),
    InfoAssignment(InfoAssignment),
    AddToList {
        list_name: String,
        element: ListElement,
    },
    SetListElement {
        list_name: String,
        index: Expression,
        element: ListElement,
    },
    Expression(Expression),
    SecretUp(String),
    Out(Expression),
    Stop(Option<Expression>),
    Fail(Expression),
    ErrorReturn {
        message: Expression,
        code: Expression,
    },
    Return(Expression),
    If(IfStatement),
    Match(MatchStatement),
    While(WhileStatement),
    Pick(PickStatement),
    Break,
    Continue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariableDecl {
    pub kind: VariableKind,
    pub value_type: ValueType,
    pub name: String,
    pub initial_value: Expression,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListDecl {
    pub name: String,
    pub elements: Vec<ListElement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DictDecl {
    pub name: String,
    pub entries: Vec<DictEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DictEntry {
    pub key: String,
    pub kind: VariableKind,
    pub value_type: ValueType,
    pub value: Expression,
    pub reserves: Vec<Expression>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListElement {
    pub value: Expression,
    pub protection: Option<ProtectionLevel>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VTimeDecl {
    pub name: String,
    pub initial_value: Expression,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    pub name: String,
    pub params: Vec<String>,
    pub param_contracts: Vec<FunctionContract>,
    pub return_contract: FunctionContract,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StationDecl {
    pub name: String,
    pub fields: Vec<StationFieldDecl>,
    pub links: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StationFieldDecl {
    pub access: StationAccess,
    pub declaration: Box<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadDecl {
    pub name: String,
    pub fields: Vec<Statement>,
    pub start: String,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationAccess {
    Read,
    Write,
}

/// A function contract is intentionally separate from declaration syntax.
/// `None` for either component denotes the polymorphic `anys VTime` surface:
/// any value type is accepted and its protection is determined at the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FunctionContract {
    pub value_type: Option<ValueType>,
    pub protection: Option<ProtectionLevel>,
}

impl FunctionContract {
    pub const fn anys_vtime() -> Self {
        Self { value_type: None, protection: None }
    }

    pub const fn anys(value_type: ValueType) -> Self {
        Self { value_type: Some(value_type), protection: None }
    }

    pub const fn exact(value_type: ValueType, protection: ProtectionLevel) -> Self {
        Self { value_type: Some(value_type), protection: Some(protection) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableKind {
    Av,
    Asv,
    Sasv,
}

impl VariableKind {
    fn protection(self) -> ProtectionLevel {
        match self {
            Self::Av => ProtectionLevel::Av,
            Self::Asv => ProtectionLevel::Asv,
            Self::Sasv => ProtectionLevel::Sasv,
        }
    }
}

impl fmt::Display for VariableKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Av => "AV",
            Self::Asv => "ASV",
            Self::Sasv => "SASV",
        };
        f.write_str(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProtectionLevel {
    Av,
    Asv,
    Sasv,
}

impl fmt::Display for ProtectionLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Av => "AV",
            Self::Asv => "ASV",
            Self::Sasv => "SASV",
        };
        f.write_str(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    Int,
    Float,
    Bool,
    Str,
    Bytes,
    Json,
    List,
    Dict,
}

impl ValueType {
    pub fn parse_decl_keyword(input: &str) -> Option<(VariableKind, Self)> {
        let (kind, value_type) = if let Some(value_type) = input.strip_prefix("SASV") {
            (VariableKind::Sasv, value_type)
        } else if let Some(value_type) = input.strip_prefix("ASV") {
            (VariableKind::Asv, value_type)
        } else {
            (VariableKind::Av, input.strip_prefix("AV")?)
        };

        let value_type = match value_type {
            "Int" => Self::Int,
            "Float" => Self::Float,
            "Bool" => Self::Bool,
            "Str" => Self::Str,
            "Bytes" => Self::Bytes,
            "Json" => Self::Json,
            _ => return None,
        };

        Some((kind, value_type))
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Int => "Int",
            Self::Float => "Float",
            Self::Bool => "Bool",
            Self::Str => "Str",
            Self::Bytes => "Bytes",
            Self::Json => "Json",
            Self::List => "List",
            Self::Dict => "Dict",
        };
        f.write_str(name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub name: String,
    pub operator: AssignmentOperator,
    pub value: Expression,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignmentOperator {
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    RemAssign,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InfoAssignment {
    pub type_target: String,
    pub protection_target: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IfStatement {
    pub condition: Expression,
    pub body: Vec<Statement>,
    pub else_if_branches: Vec<ElseIfBranch>,
    pub else_body: Option<Vec<Statement>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ElseIfBranch {
    pub condition: Expression,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WhileStatement {
    pub condition: Expression,
    pub limit: Expression,
    pub body: Vec<Statement>,
    pub limit_body: Option<Vec<Statement>>,
    pub else_body: Option<Vec<Statement>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchStatement {
    pub value: Expression,
    pub cases: Vec<MatchCase>,
    pub default_body: Option<Vec<Statement>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchCase {
    pub patterns: Vec<MatchPattern>,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MatchPattern {
    Value(Expression),
    InclusiveRange { start: Expression, end: Expression },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PickStatement {
    pub value: Expression,
    pub item_name: String,
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    Literal(Value),
    ListLiteral(Vec<ListElement>),
    None,
    Input,
    NamedInput(String),
    SecretInput,
    Unpack(Box<Expression>),
    Variable(String),
    Call {
        name: String,
        args: Vec<Expression>,
        /// Optional source labels for positional arguments.  Labels are
        /// checked against the declared parameter at the same position and
        /// erased before runtime lowering.
        arg_names: Vec<Option<String>>,
    },
    Index {
        target: Box<Expression>,
        index: Box<Expression>,
    },
    Slice {
        target: Box<Expression>,
        start: Option<Box<Expression>>,
        end: Option<Box<Expression>>,
        step: Option<Box<Expression>>,
    },
    Unary {
        operator: UnaryOperator,
        expression: Box<Expression>,
    },
    Binary {
        left: Box<Expression>,
        operator: BinaryOperator,
        right: Box<Expression>,
    },
    SelfCheck(String),
    Grouped(Box<Expression>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    Negate,
    Not,
    FromEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Equal,
    NotEqual,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,
    And,
    Or,
    Rem,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Bytes(Vec<u8>),
    Json(String),
}

impl Value {
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::Int(_) => ValueType::Int,
            Self::Float(_) => ValueType::Float,
            Self::Bool(_) => ValueType::Bool,
            Self::Str(_) => ValueType::Str,
            Self::Bytes(_) => ValueType::Bytes,
            Self::Json(_) => ValueType::Json,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExpressionInfo {
    value_type: DynamicType,
    protection: ProtectionLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DynamicType {
    Value(ValueType),
    VTime,
    None,
    Input,
    SecretInput,
}

impl ExpressionInfo {
    fn value(value_type: ValueType, protection: ProtectionLevel) -> Self {
        Self {
            value_type: DynamicType::Value(value_type),
            protection,
        }
    }

    fn is_assignable_to(self, value_type: ValueType, target_protection: ProtectionLevel) -> bool {
        self.protection <= target_protection
            && match self.value_type {
                DynamicType::Value(actual) => actual == value_type,
                DynamicType::VTime
                | DynamicType::None
                | DynamicType::Input
                | DynamicType::SecretInput => true,
            }
    }

    fn reported_type(self) -> ValueType {
        match self.value_type {
            DynamicType::Value(value_type) => value_type,
            DynamicType::VTime
            | DynamicType::None
            | DynamicType::Input
            | DynamicType::SecretInput => ValueType::Str,
        }
    }
}

impl fmt::Display for ExpressionInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.value_type {
            DynamicType::Value(value_type) => write!(f, "{value_type}:{}", self.protection),
            DynamicType::VTime => write!(f, "VTime:{}", self.protection),
            DynamicType::None => f.write_str("NONE"),
            DynamicType::Input => f.write_str("input"),
            DynamicType::SecretInput => f.write_str("secret input"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    CompositionDirectiveNotTopLevel,
    DuplicateInclude(String),
    DuplicateExclude {
        library: String,
        symbol: String,
    },
    DuplicateNamespaceDirective,
    NamespaceDirectiveConflict,
    DuplicateNamespace(String),
    NamespaceNotIncluded(String),
    NamespaceConflict {
        symbol: String,
        namespaces: Vec<String>,
    },
    StandardPrefixRequired(String),
    MissingMain,
    DuplicateMain,
    InvalidMainSignature,
    TopLevelExecutableStatement,
    MainMayNotReturn,
    UnknownLibrary(String),
    UnknownLibrarySymbol {
        library: String,
        symbol: String,
    },
    ExcludedSymbol {
        library: String,
        symbol: String,
    },
    DuplicateVariable(String),
    DuplicateFunction(String),
    InvalidName(String),
    UnknownVariable(String),
    UnknownFunction(String),
    WrongArgumentCount {
        name: String,
        expected: usize,
        actual: usize,
    },
    TypeMismatch {
        name: String,
        expected: ValueType,
        actual: ValueType,
    },
    ProtectionDowngrade {
        name: String,
        source: ProtectionLevel,
        target: ProtectionLevel,
    },
    ProtectionMismatch {
        name: String,
        expected: ProtectionLevel,
        actual: ProtectionLevel,
    },
    InvalidAssignmentTarget(String),
    InvalidOperation(String),
    InvalidLoopLimit(i64),
    InvalidMatchRange,
    OverlappingMatchPattern,
    BreakOutsideLoop,
    ContinueOutsideLoop,
    ReturnOutsideFunction,
    SecretExpressionDenied(String),
}

pub fn validate_program(program: &Program) -> Result<(), CheckError> {
    let mut checker = Checker::default();
    let statements = checker.collect_composition(&program.statements)?;
    validate_station_graph(&statements)?;
    checker.collect_functions(&statements)?;
    checker.check_namespace_conflicts()?;
    checker.check_statements(&statements)
}

pub fn validate_executable_program(program: &Program) -> Result<(), CheckError> {
    let mut checker = Checker {
        require_std_prefix: true,
        ..Checker::default()
    };
    let statements = checker.collect_composition(&program.statements)?;
    validate_station_graph(&statements)?;
    checker.validate_executable_shape(&statements)?;
    checker.collect_functions(&statements)?;
    checker.check_namespace_conflicts()?;
    checker.check_statements(&statements)
}

pub fn validate_executable_structure(program: &Program) -> Result<(), CheckError> {
    let checker = Checker::default();
    let std_open = program.statements.iter().any(|statement| match statement {
        Statement::UsingNamespace(namespace) => namespace == "std",
        Statement::NoConflicts(namespaces) => namespaces.iter().any(|name| name == "std"),
        _ => false,
    });
    let statements = program
        .statements
        .iter()
        .filter(|statement| {
            !matches!(
                statement,
                Statement::Include(_)
                    | Statement::Exclude { .. }
                    | Statement::UsingNamespace(_)
                    | Statement::NoConflicts(_)
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    checker.validate_executable_shape(&statements)?;
    validate_station_graph(&statements)?;
    validate_standard_call_prefixes(&statements, std_open)?;
    validate_named_call_labels(&statements)
}

pub fn validate_program_with_prelude(
    prelude: &Program,
    program: &Program,
) -> Result<(), CheckError> {
    let mut checker = Checker::default();
    checker.collect_functions(&prelude.statements)?;
    checker.check_statements(&prelude.statements)?;

    let statements = checker.collect_composition(&program.statements)?;
    validate_station_graph(&statements)?;
    checker.collect_functions(&statements)?;
    checker.check_namespace_conflicts()?;
    checker.check_statements(&statements)
}

pub fn validate_executable_program_with_prelude(
    prelude: &Program,
    program: &Program,
) -> Result<(), CheckError> {
    let mut checker = Checker::default();
    checker.collect_functions(&prelude.statements)?;
    checker.check_statements(&prelude.statements)?;

    checker.require_std_prefix = true;
    let statements = checker.collect_composition(&program.statements)?;
    validate_station_graph(&statements)?;
    checker.validate_executable_shape(&statements)?;
    checker.collect_functions(&statements)?;
    checker.check_namespace_conflicts()?;
    checker.check_statements(&statements)
}

pub fn validate_station_graph(statements: &[Statement]) -> Result<(), CheckError> {
    let mut names = HashSet::new();
    let mut field_owners = HashMap::new();
    let mut station_links = HashMap::new();
    for statement in statements {
        let Statement::StationDecl(station) = statement else { continue };
        validate_variable_name(&station.name)?;
        if !names.insert(station.name.as_str()) {
            return Err(CheckError::InvalidOperation(format!("duplicate station `{}`", station.name)));
        }
        station_links.insert(station.name.as_str(), station.links.as_slice());
        let mut local_fields = HashSet::new();
        for field in &station.fields {
            let name = match field.declaration.as_ref() {
                Statement::VariableDecl(decl) => &decl.name,
                Statement::ListDecl(decl) => &decl.name,
                _ => return Err(CheckError::InvalidOperation("station field requires a typed declaration".to_owned())),
            };
            validate_variable_name(name)?;
            if !local_fields.insert(name.as_str()) {
                return Err(CheckError::InvalidOperation(format!("duplicate field `{name}` in station `{}`", station.name)));
            }
            if let Some(owner) = field_owners.insert(name.as_str(), station.name.as_str()) {
                return Err(CheckError::InvalidOperation(format!("field `{name}` belongs to both `{owner}` and `{}`", station.name)));
            }
        }
    }
    for statement in statements {
        let Statement::StationDecl(station) = statement else { continue };
        let mut links = HashSet::new();
        for target in &station.links {
            if !names.contains(target.as_str()) {
                return Err(CheckError::InvalidOperation(format!("station `{}` links to unknown station `{target}`", station.name)));
            }
            if !links.insert(target.as_str()) {
                return Err(CheckError::InvalidOperation(format!("duplicate link from `{}` to `{target}`", station.name)));
            }
        }
    }
    let mut thread_names = HashSet::new();
    for statement in statements {
        let Statement::ThreadDecl(thread) = statement else { continue };
        validate_variable_name(&thread.name)?;
        if !thread_names.insert(thread.name.as_str()) {
            return Err(CheckError::InvalidOperation(format!("duplicate thread `{}`", thread.name)));
        }
        if !names.contains(thread.start.as_str()) {
            return Err(CheckError::InvalidOperation(format!("thread `{}` starts at unknown station `{}`", thread.name, thread.start)));
        }
        let mut private_names = HashSet::new();
        for field in &thread.fields {
            let name = match field {
                Statement::VariableDecl(decl) => &decl.name,
                Statement::ListDecl(decl) => &decl.name,
                _ => return Err(CheckError::InvalidOperation("thread field requires a typed declaration".to_owned())),
            };
            validate_variable_name(name)?;
            if !private_names.insert(name.as_str()) {
                return Err(CheckError::InvalidOperation(format!("duplicate private field `{name}` in thread `{}`", thread.name)));
            }
            if field_owners.contains_key(name.as_str()) {
                return Err(CheckError::InvalidOperation(format!("private field `{name}` conflicts with a station field")));
            }
        }
        let reserved = field_owners.keys().copied().chain(private_names.iter().copied()).collect();
        validate_thread_body_declarations(thread, &reserved)?;
        let flow = validate_thread_routes(
            &thread.body,
            HashSet::from([thread.start.clone()]),
            &thread.name,
            &station_links,
        )?;
        if !flow.breaks.is_empty() || !flow.continues.is_empty() {
            return Err(CheckError::InvalidOperation("break/continue outside thread loop".to_owned()));
        }
    }
    Ok(())
}

/// Train work shares runtime slots with its private fields and the occupied station.
/// A local declaration with either name would replace that slot instead of shadowing it.
pub fn validate_thread_body_declarations(
    thread: &ThreadDecl,
    reserved: &HashSet<&str>,
) -> Result<(), CheckError> {
    fn walk(body: &[Statement], thread: &str, reserved: &HashSet<&str>) -> Result<(), CheckError> {
        for statement in body {
            let declared = match statement {
                Statement::VariableDecl(decl) => Some(decl.name.as_str()),
                Statement::InferredDecl { name, .. } => Some(name.as_str()),
                Statement::ListDecl(decl) => Some(decl.name.as_str()),
                Statement::DictDecl(decl) => Some(decl.name.as_str()),
                Statement::VTimeDecl(decl) => Some(decl.name.as_str()),
                Statement::Pick(pick) => Some(pick.item_name.as_str()),
                _ => None,
            };
            if let Some(name) = declared {
                if reserved.contains(name) {
                    return Err(CheckError::InvalidOperation(format!(
                        "declaration `{name}` in thread `{thread}` conflicts with a train or station field"
                    )));
                }
            }
            match statement {
                Statement::If(branches) => {
                    walk(&branches.body, thread, reserved)?;
                    for branch in &branches.else_if_branches { walk(&branch.body, thread, reserved)?; }
                    if let Some(body) = &branches.else_body { walk(body, thread, reserved)?; }
                }
                Statement::While(loop_body) => {
                    walk(&loop_body.body, thread, reserved)?;
                    if let Some(body) = &loop_body.limit_body { walk(body, thread, reserved)?; }
                    if let Some(body) = &loop_body.else_body { walk(body, thread, reserved)?; }
                }
                Statement::Match(branches) => {
                    for case in &branches.cases { walk(&case.body, thread, reserved)?; }
                    if let Some(body) = &branches.default_body { walk(body, thread, reserved)?; }
                }
                Statement::Pick(pick) => walk(&pick.body, thread, reserved)?,
                _ => {}
            }
        }
        Ok(())
    }
    walk(&thread.body, &thread.name, reserved)
}

#[derive(Default)]
struct ThreadRoutes {
    next: HashSet<String>,
    breaks: HashSet<String>,
    continues: HashSet<String>,
}

impl ThreadRoutes {
    fn merge(&mut self, other: Self) {
        self.next.extend(other.next);
        self.breaks.extend(other.breaks);
        self.continues.extend(other.continues);
    }
}

fn validate_thread_routes(
    body: &[Statement],
    mut current: HashSet<String>,
    thread: &str,
    links: &HashMap<&str, &[String]>,
) -> Result<ThreadRoutes, CheckError> {
    let mut flow = ThreadRoutes::default();
    for statement in body {
        if current.is_empty() { break; }
        let next = match statement {
            Statement::Go { destination, .. } => {
                for from in &current {
                    if !links[from.as_str()].contains(destination) {
                        return Err(CheckError::InvalidOperation(format!(
                            "thread `{thread}` cannot go from `{from}` to `{destination}`"
                        )));
                    }
                }
                ThreadRoutes { next: HashSet::from([destination.clone()]), ..Default::default() }
            }
            Statement::If(branches) => {
                let mut routes = validate_thread_routes(&branches.body, current.clone(), thread, links)?;
                for branch in &branches.else_if_branches {
                    routes.merge(validate_thread_routes(&branch.body, current.clone(), thread, links)?);
                }
                if let Some(body) = &branches.else_body {
                    routes.merge(validate_thread_routes(body, current.clone(), thread, links)?);
                } else {
                    routes.next.extend(current.clone());
                }
                routes
            }
            Statement::While(loop_body) => {
                let mut head = current.clone();
                let mut breaks = HashSet::new();
                loop {
                    let body_routes = validate_thread_routes(&loop_body.body, head.clone(), thread, links)?;
                    breaks.extend(body_routes.breaks);
                    let mut next_head = current.clone();
                    next_head.extend(body_routes.next);
                    next_head.extend(body_routes.continues);
                    if next_head == head { break; }
                    head = next_head;
                }
                let mut routes = ThreadRoutes { next: head.clone(), ..Default::default() };
                routes.next.extend(breaks);
                if let Some(body) = &loop_body.limit_body {
                    routes.merge(validate_thread_routes(body, head, thread, links)?);
                }
                if let Some(body) = &loop_body.else_body {
                    routes.merge(validate_thread_routes(body, current.clone(), thread, links)?);
                }
                routes
            }
            Statement::Match(branches) => {
                let mut routes = ThreadRoutes::default();
                for case in &branches.cases {
                    routes.merge(validate_thread_routes(&case.body, current.clone(), thread, links)?);
                }
                if let Some(body) = &branches.default_body {
                    routes.merge(validate_thread_routes(body, current.clone(), thread, links)?);
                } else {
                    routes.next.extend(current.clone());
                }
                routes
            }
            Statement::Pick(pick) => {
                let mut head = current.clone();
                let mut breaks = HashSet::new();
                loop {
                    let body_routes = validate_thread_routes(&pick.body, head.clone(), thread, links)?;
                    breaks.extend(body_routes.breaks);
                    let mut next_head = current.clone();
                    next_head.extend(body_routes.next);
                    next_head.extend(body_routes.continues);
                    if next_head == head { break; }
                    head = next_head;
                }
                let mut routes = ThreadRoutes { next: head, ..Default::default() };
                routes.next.extend(breaks);
                routes
            }
            Statement::Stop(_) | Statement::Fail(_) | Statement::ErrorReturn { .. } | Statement::Return(_) => ThreadRoutes::default(),
            Statement::Break => ThreadRoutes { breaks: current.clone(), ..Default::default() },
            Statement::Continue => ThreadRoutes { continues: current.clone(), ..Default::default() },
            _ => ThreadRoutes { next: current.clone(), ..Default::default() },
        };
        current = next.next;
        flow.breaks.extend(next.breaks);
        flow.continues.extend(next.continues);
    }
    flow.next = current;
    Ok(flow)
}

#[derive(Default)]
struct Checker {
    symbols: HashMap<String, Symbol>,
    /// Station fields are visible to train bodies, but are not ordinary
    /// globals.  Keep them in a separate table so a top-level program cannot
    /// accidentally read a station slot outside a train.
    station_fields: HashMap<String, Symbol>,
    functions: HashMap<String, FunctionSignature>,
    vtime_scopes: Vec<HashMap<String, ProtectionLevel>>,
    vtime_alias_scopes: Vec<HashMap<String, Option<String>>>,
    loop_depth: usize,
    function_depth: usize,
    thread_depth: usize,
    included_libraries: HashSet<String>,
    excluded_base_symbols: HashSet<String>,
    excluded_standard_libraries: HashMap<String, String>,
    opened_namespaces: Vec<String>,
    namespace_directive_seen: bool,
    require_std_prefix: bool,
    checking_main: bool,
    return_contract: Option<FunctionContract>,
    visible_projection_states: HashMap<String, VisibleProjectionState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisibleProjectionState {
    Clear,
    ActiveFlag,
    ActiveInt,
    Unknown,
}

#[derive(Debug, Clone)]
struct FunctionSignature {
    param_names: Vec<String>,
    params: Vec<FunctionContract>,
    return_contract: FunctionContract,
}

#[derive(Debug, Clone, Copy)]
enum Symbol {
    Absolute {
        kind: VariableKind,
        value_type: ValueType,
    },
    List {
        protection: ProtectionLevel,
    },
    Dict {
        protection: ProtectionLevel,
    },
}

impl Checker {
    fn collect_composition(
        &mut self,
        statements: &[Statement],
    ) -> Result<Vec<Statement>, CheckError> {
        for statement in statements {
            if let Statement::Include(library) = statement {
                validate_composition_name(library)?;
                if library != "std" && library != "base" {
                    return Err(CheckError::UnknownLibrary(library.clone()));
                }
                if !self.included_libraries.insert(library.clone()) {
                    return Err(CheckError::DuplicateInclude(library.clone()));
                }
            }
        }

        for statement in statements {
            if let Statement::Exclude { symbol, library } = statement {
                validate_composition_name(library)?;
                validate_composition_name(symbol)?;
                if library != "std" && library != "base" {
                    return Err(CheckError::UnknownLibrary(library.clone()));
                }
                if !is_base_export(symbol) {
                    return Err(CheckError::UnknownLibrarySymbol {
                        library: library.clone(),
                        symbol: symbol.clone(),
                    });
                }
                if !self.excluded_base_symbols.insert(symbol.clone()) {
                    return Err(CheckError::DuplicateExclude {
                        library: library.clone(),
                        symbol: symbol.clone(),
                    });
                }
                self.excluded_standard_libraries
                    .insert(symbol.clone(), library.clone());
            }
        }

        for statement in statements {
            match statement {
                Statement::UsingNamespace(namespace) => {
                    validate_composition_name(namespace)?;
                    if self.namespace_directive_seen {
                        return Err(CheckError::DuplicateNamespaceDirective);
                    }
                    self.namespace_directive_seen = true;
                    if namespace != "std"
                        && namespace != "base"
                        && !self.included_libraries.contains(namespace)
                    {
                        return Err(CheckError::NamespaceNotIncluded(namespace.clone()));
                    }
                    self.opened_namespaces.push(namespace.clone());
                }
                Statement::NoConflicts(namespaces) => {
                    if self.namespace_directive_seen {
                        return Err(CheckError::DuplicateNamespaceDirective);
                    }
                    self.namespace_directive_seen = true;
                    if namespaces.len() < 2 {
                        return Err(CheckError::InvalidOperation(
                            "nc requires at least two namespaces".to_owned(),
                        ));
                    }
                    let mut seen = HashSet::new();
                    for namespace in namespaces {
                        validate_composition_name(namespace)?;
                        if !seen.insert(namespace.clone()) {
                            return Err(CheckError::DuplicateNamespace(namespace.clone()));
                        }
                        if namespace != "std"
                            && namespace != "base"
                            && !self.included_libraries.contains(namespace)
                        {
                            return Err(CheckError::NamespaceNotIncluded(namespace.clone()));
                        }
                        self.opened_namespaces.push(namespace.clone());
                    }
                }
                _ => {}
            }
        }

        Ok(statements
            .iter()
            .filter(|statement| {
                !matches!(
                    statement,
                    Statement::Include(_)
                        | Statement::Exclude { .. }
                        | Statement::UsingNamespace(_)
                        | Statement::NoConflicts(_)
                )
            })
            .cloned()
            .collect())
    }

    fn require_base_export(&self, symbol: &str) -> Result<(), CheckError> {
        if self.excluded_base_symbols.contains(symbol) {
            Err(CheckError::ExcludedSymbol {
                library: self
                    .excluded_standard_libraries
                    .get(symbol)
                    .cloned()
                    .unwrap_or_else(|| "std".to_owned()),
                symbol: symbol.to_owned(),
            })
        } else {
            Ok(())
        }
    }

    fn collect_functions(&mut self, statements: &[Statement]) -> Result<(), CheckError> {
        for statement in statements {
            if let Statement::FunctionDecl(function) = statement {
                if function.name != "std::main" {
                    validate_variable_name(&function.name)?;
                }
                if self.functions.contains_key(&function.name) {
                    return Err(CheckError::DuplicateFunction(function.name.clone()));
                }
                if function.params.len() != function.param_contracts.len() {
                    return Err(CheckError::InvalidOperation(format!(
                        "function `{}` has malformed parameter contracts", function.name
                    )));
                }
                self.functions.insert(function.name.clone(), FunctionSignature {
                    param_names: function.params.clone(),
                    params: function.param_contracts.clone(),
                    return_contract: function.return_contract,
                });
            }
        }
        Ok(())
    }

    fn validate_executable_shape(&self, statements: &[Statement]) -> Result<(), CheckError> {
        let mains = statements
            .iter()
            .filter_map(|statement| match statement {
                Statement::FunctionDecl(function) if function.name == "std::main" => Some(function),
                Statement::Decorated { target, .. } => match target.as_ref() {
                    Statement::FunctionDecl(function) if function.name == "std::main" => Some(function),
                    _ => None,
                },
                _ => None,
            })
            .collect::<Vec<_>>();
        match mains.as_slice() {
            [] => return Err(CheckError::MissingMain),
            [_] => {}
            _ => return Err(CheckError::DuplicateMain),
        }
        let main = mains[0];
        if !main.params.is_empty() {
            return Err(CheckError::InvalidMainSignature);
        }
        if !block_definitely_returns(&main.body) {
            return Err(CheckError::MainMayNotReturn);
        }
        if statements.iter().any(|statement| {
            !matches!(
                statement,
                Statement::VariableDecl(_)
                    | Statement::InferredDecl { .. }
                    | Statement::ListDecl(_)
                    | Statement::DictDecl(_)
                    | Statement::VTimeDecl(_)
                    | Statement::FunctionDecl(_)
                    | Statement::DecoratorDecl { .. }
                    | Statement::StationDecl(_)
                    | Statement::ThreadDecl(_)
                    | Statement::Decorated { .. }
            )
        }) {
            return Err(CheckError::TopLevelExecutableStatement);
        }
        Ok(())
    }

    fn check_namespace_conflicts(&self) -> Result<(), CheckError> {
        if self.opened_namespaces.len() < 2 {
            return Ok(());
        }
        let mut owners: HashMap<String, Vec<String>> = HashMap::new();
        for namespace in &self.opened_namespaces {
            if namespace == "std" {
                for symbol in STANDARD_EXPORTS {
                    if !self.excluded_base_symbols.contains(*symbol) {
                        owners
                            .entry((*symbol).to_owned())
                            .or_default()
                            .push(namespace.clone());
                    }
                }
                continue;
            }
            for function in self.functions.keys() {
                if let Some(symbol) = namespace_symbol(function, namespace) {
                    owners
                        .entry(symbol.to_owned())
                        .or_default()
                        .push(namespace.clone());
                }
            }
        }
        if let Some((symbol, namespaces)) = owners.into_iter().find(|(_, owners)| owners.len() > 1)
        {
            return Err(CheckError::NamespaceConflict { symbol, namespaces });
        }
        Ok(())
    }

    fn check_statements(&mut self, statements: &[Statement]) -> Result<(), CheckError> {
        // Station declarations may appear after a thread declaration.  Gather
        // their field symbols before checking any body, while keeping those
        // symbols out of the normal global namespace.
        if self.function_depth == 0 && self.thread_depth == 0 {
            self.collect_station_fields(statements)?;
        }
        for statement in statements {
            self.check_statement(statement)?;
        }
        Ok(())
    }

    fn collect_station_fields(&mut self, statements: &[Statement]) -> Result<(), CheckError> {
        for statement in statements {
            let Statement::StationDecl(station) = statement else { continue };
            for field in &station.fields {
                match field.declaration.as_ref() {
                    Statement::VariableDecl(decl) => {
                        self.station_fields.insert(
                            decl.name.clone(),
                            Symbol::Absolute {
                                kind: decl.kind,
                                value_type: decl.value_type,
                            },
                        );
                    }
                    Statement::ListDecl(decl) => {
                        let protection = decl
                            .elements
                            .iter()
                            .filter_map(|element| element.protection)
                            .max()
                            .unwrap_or(ProtectionLevel::Av);
                        self.station_fields
                            .insert(decl.name.clone(), Symbol::List { protection });
                    }
                    _ => unreachable!("station graph validation checked field declarations"),
                }
            }
        }
        Ok(())
    }

    fn check_statement(&mut self, statement: &Statement) -> Result<(), CheckError> {
        match statement {
            Statement::Include(_)
            | Statement::Exclude { .. }
            | Statement::UsingNamespace(_)
            | Statement::NoConflicts(_) => Err(CheckError::CompositionDirectiveNotTopLevel),
            Statement::DecoratorDecl { .. } | Statement::Decorated { .. } => Err(
                CheckError::InvalidOperation("decorators must be lowered before execution".to_owned())
            ),
            Statement::VariableDecl(decl) => self.check_variable_decl(decl),
            Statement::InferredDecl { name, initial_value } => {
                validate_variable_name(name)?;
                if self.name_exists(name) || self.functions.contains_key(name) {
                    return Err(CheckError::DuplicateVariable(name.clone()));
                }
                let actual = self.check_expression(initial_value)?;
                if actual.protection != ProtectionLevel::Av {
                    return Err(CheckError::SecretExpressionDenied(name.clone()));
                }
                let DynamicType::Value(value_type) = actual.value_type else {
                    return Err(CheckError::InvalidOperation(format!(
                        "cannot infer a static type for `{name}`; use an explicit declaration"
                    )));
                };
                let symbol = if value_type == ValueType::List {
                    Symbol::List { protection: ProtectionLevel::Av }
                } else if value_type == ValueType::Dict {
                    Symbol::Dict { protection: ProtectionLevel::Av }
                } else {
                    Symbol::Absolute { kind: VariableKind::Av, value_type }
                };
                self.symbols.insert(name.clone(), symbol);
                Ok(())
            },
            Statement::ListDecl(decl) => self.check_list_decl(decl),
            Statement::DictDecl(decl) => self.check_dict_decl(decl),
            Statement::SetDictElement { dict_name, key, value } => {
                let Some(Symbol::Dict { .. }) = self.symbols.get(dict_name).copied() else {
                    return Err(CheckError::UnknownVariable(dict_name.clone()));
                };
                let key_info = self.check_expression(key)?;
                if !matches!(key_info.value_type, DynamicType::Value(ValueType::Str | ValueType::Int | ValueType::Float) | DynamicType::VTime) {
                    return Err(CheckError::InvalidOperation("dict keys must be Str, Int, or Float".to_owned()));
                }
                self.check_expression(value)?;
                Ok(())
            }
            Statement::VTimeDecl(decl) => self.check_vtime_decl(decl),
            Statement::FunctionDecl(function) => self.check_function_decl(function),
            Statement::StationDecl(station) => self.check_station_decl(station),
            Statement::ThreadDecl(thread) => self.check_thread_decl(thread),
            Statement::SecretVisibleBlock { source, body } => {
                self.check_secret_visible_block(source, body, ValueType::Bool, None)
            }
            Statement::SecretVisibleIntBlock { source, min, max, body } => {
                let Some(min) = integer_literal_value(min) else {
                    return Err(CheckError::InvalidOperation("AUTO_VISIBLE_INT bounds must be integer literals".to_owned()));
                };
                let Some(max) = integer_literal_value(max) else {
                    return Err(CheckError::InvalidOperation("AUTO_VISIBLE_INT bounds must be integer literals".to_owned()));
                };
                if min > max {
                    return Err(CheckError::InvalidOperation("AUTO_VISIBLE_INT min must not exceed max".to_owned()));
                }
                self.check_secret_visible_block(source, body, ValueType::Int, Some((min, max)))
            }
            Statement::TimedIf(_) => Err(CheckError::InvalidOperation(
                "TIMED_IF is only valid inside a secret red zone".to_owned(),
            )),
            Statement::Go { guard, .. } => {
                if self.thread_depth == 0 {
                    return Err(CheckError::InvalidOperation("go requires a thread body".to_owned()));
                }
                if let Some(guard) = guard {
                    self.require_bool(guard)?;
                }
                Ok(())
            }
            Statement::Assignment(assignment) => self.check_assignment(assignment),
            Statement::InfoAssignment(assignment) => self.check_info_assignment(assignment),
            Statement::AddToList { list_name, element } => {
                self.require_base_export("add")?;
                self.check_add_to_list(list_name, element)
            }
            Statement::SetListElement {
                list_name,
                index,
                element,
            } => {
                self.require_base_export("set")?;
                self.check_set_list_element(list_name, index, element)
            }
            Statement::Expression(expression) => {
                self.check_expression(expression)?;
                Ok(())
            }
            Statement::SecretUp(name) => self.check_secretup(name),
            Statement::Out(expression) => self.check_out(expression),
            Statement::Stop(reason) => {
                if let Some(reason) = reason {
                    self.check_public_external(reason)?;
                }
                Ok(())
            }
            Statement::Fail(reason) => {
                self.check_public_external(reason)?;
                Ok(())
            }
            Statement::ErrorReturn { message, code } => {
                if self.function_depth == 0 {
                    return Err(CheckError::ReturnOutsideFunction);
                }
                let message = self.check_expression(message)?;
                if !matches!(
                    message.value_type,
                    DynamicType::Value(ValueType::Str) | DynamicType::VTime
                ) || message.protection != ProtectionLevel::Av
                {
                    return Err(CheckError::TypeMismatch {
                        name: "ERR message".to_owned(),
                        expected: ValueType::Str,
                        actual: message.reported_type(),
                    });
                }
                let code = self.check_expression(code)?;
                if !matches!(
                    code.value_type,
                    DynamicType::Value(ValueType::Int) | DynamicType::VTime
                ) || code.protection != ProtectionLevel::Av
                {
                    return Err(CheckError::TypeMismatch {
                        name: "ERR code".to_owned(),
                        expected: ValueType::Int,
                        actual: code.reported_type(),
                    });
                }
                Ok(())
            }
            Statement::Return(expression) => {
                if self.function_depth == 0 {
                    return Err(CheckError::ReturnOutsideFunction);
                }
                let info = self.check_expression(expression)?;
                if self.checking_main
                    && (!matches!(info.value_type, DynamicType::Value(ValueType::Int))
                        || info.protection != ProtectionLevel::Av)
                {
                    return Err(CheckError::InvalidMainSignature);
                }
                if let Some(contract) = self.return_contract {
                    self.ensure_contract_accepts("return", info, contract)?;
                }
                Ok(())
            }
            Statement::If(if_statement) => self.check_if(if_statement),
            Statement::Match(match_statement) => self.check_match(match_statement),
            Statement::While(while_statement) => self.check_while(while_statement),
            Statement::Pick(pick_statement) => self.check_pick(pick_statement),
            Statement::Break => {
                if self.loop_depth == 0 {
                    Err(CheckError::BreakOutsideLoop)
                } else {
                    Ok(())
                }
            }
            Statement::Continue => {
                if self.loop_depth == 0 {
                    Err(CheckError::ContinueOutsideLoop)
                } else {
                    Ok(())
                }
            }
        }
    }

    fn check_variable_decl(&mut self, decl: &VariableDecl) -> Result<(), CheckError> {
        validate_variable_name(&decl.name)?;
        if self.name_exists(&decl.name) || self.functions.contains_key(&decl.name) {
            return Err(CheckError::DuplicateVariable(decl.name.clone()));
        }

        let actual = self.check_expression(&decl.initial_value)?;
        let target_protection = decl.kind.protection();
        if matches!(actual.value_type, DynamicType::SecretInput) && decl.kind != VariableKind::Asv {
            return Err(CheckError::SecretExpressionDenied(decl.name.clone()));
        }
        if decl.kind == VariableKind::Sasv
            && matches!(
                actual.value_type,
                DynamicType::Input | DynamicType::SecretInput
            )
        {
            return Err(CheckError::SecretExpressionDenied(decl.name.clone()));
        }
        self.ensure_assignable(&decl.name, actual, decl.value_type, target_protection)?;

        self.symbols.insert(
            decl.name.clone(),
            Symbol::Absolute {
                kind: decl.kind,
                value_type: decl.value_type,
            },
        );
        Ok(())
    }

    fn check_station_decl(&mut self, station: &StationDecl) -> Result<(), CheckError> {
        if self.function_depth != 0 {
            return Err(CheckError::InvalidOperation(
                "station declaration must be top level".to_owned(),
            ));
        }
        for field in &station.fields {
            match field.declaration.as_ref() {
                Statement::VariableDecl(decl) => {
                    let actual = self.check_expression(&decl.initial_value)?;
                    let protection = decl.kind.protection();
                    self.ensure_assignable(&decl.name, actual, decl.value_type, protection)?;
                }
                Statement::ListDecl(decl) => {
                    for element in &decl.elements {
                        self.check_list_element(element)?;
                    }
                }
                _ => unreachable!("station graph validation checked field declarations"),
            }
        }
        Ok(())
    }

    fn check_thread_decl(&mut self, thread: &ThreadDecl) -> Result<(), CheckError> {
        if self.function_depth != 0 || self.thread_depth != 0 {
            return Err(CheckError::InvalidOperation(
                "thread declaration must be top level".to_owned(),
            ));
        }

        // A train owns its private fields and may also observe/write the
        // fields of the station at which it is currently parked.  The graph
        // checker validates which station transitions are legal; this scope
        // makes the body type-check against the complete set of slots without
        // exposing station fields to ordinary top-level code.
        let saved_symbols = std::mem::take(&mut self.symbols);
        let saved_visible_projection_states = self.visible_projection_states.clone();
        // A train body keeps access to the program/library globals that the
        // host scheduler clones for each train.  Station fields are then
        // layered on top for the body currently being checked; a private
        // field cannot silently shadow either one.
        self.symbols = saved_symbols.clone();
        self.symbols.extend(self.station_fields.clone());

        let result = (|| {
            for field in &thread.fields {
                match field {
                    Statement::VariableDecl(decl) => self.check_variable_decl(decl)?,
                    Statement::ListDecl(decl) => self.check_list_decl(decl)?,
                    _ => unreachable!("station graph validation checked thread field declarations"),
                }
            }

            self.thread_depth += 1;
            let body_result = self.check_statements(&thread.body);
            self.thread_depth -= 1;
            body_result
        })();

        self.symbols = saved_symbols;
        self.visible_projection_states = saved_visible_projection_states;
        result
    }

    fn check_list_decl(&mut self, decl: &ListDecl) -> Result<(), CheckError> {
        validate_variable_name(&decl.name)?;
        if self.name_exists(&decl.name) || self.functions.contains_key(&decl.name) {
            return Err(CheckError::DuplicateVariable(decl.name.clone()));
        }
        let mut protection = ProtectionLevel::Av;
        for element in &decl.elements {
            let info = self.check_list_element(element)?;
            protection = protection.max(info.protection);
        }
        self.symbols
            .insert(decl.name.clone(), Symbol::List { protection });
        Ok(())
    }

    fn check_dict_decl(&mut self, decl: &DictDecl) -> Result<(), CheckError> {
        validate_variable_name(&decl.name)?;
        if self.name_exists(&decl.name) || self.functions.contains_key(&decl.name) {
            return Err(CheckError::DuplicateVariable(decl.name.clone()));
        }
        let mut keys = HashSet::new();
        for entry in &decl.entries {
            validate_variable_name(&entry.key)?;
            if !keys.insert(entry.key.as_str()) {
                return Err(CheckError::DuplicateVariable(entry.key.clone()));
            }
            let target_protection = entry.kind.protection();
            for value in std::iter::once(&entry.value).chain(&entry.reserves) {
                let info = self.check_expression(value)?;
                self.ensure_assignable(&entry.key, info, entry.value_type, target_protection)?;
            }
        }
        // The dictionary container is public; each entry carries its own
        // protection level and the VM rechecks that level after key lookup.
        self.symbols.insert(decl.name.clone(), Symbol::Dict { protection: ProtectionLevel::Av });
        Ok(())
    }

    fn check_list_element(&mut self, element: &ListElement) -> Result<ExpressionInfo, CheckError> {
        let mut info = self.check_expression(&element.value)?;
        if let Some(protection) = element.protection {
            if info.protection > protection {
                return Err(CheckError::ProtectionDowngrade {
                    name: "list element".to_owned(),
                    source: info.protection,
                    target: protection,
                });
            }
            info.protection = protection;
        }
        Ok(info)
    }

    fn check_vtime_decl(&mut self, decl: &VTimeDecl) -> Result<(), CheckError> {
        validate_variable_name(&decl.name)?;
        if self.name_exists(&decl.name) || self.functions.contains_key(&decl.name) {
            return Err(CheckError::DuplicateVariable(decl.name.clone()));
        }
        let info = self.check_expression(&decl.initial_value)?;
        let list_alias = self.expression_list_alias(&decl.initial_value);
        self.declare_vtime_with_alias(decl.name.clone(), info.protection, list_alias);
        Ok(())
    }

    fn check_function_decl(&mut self, function: &FunctionDecl) -> Result<(), CheckError> {
        let mut seen = HashSet::new();
        for (param, _contract) in function.params.iter().zip(&function.param_contracts) {
            validate_variable_name(param)?;
            if !seen.insert(param.clone()) {
                return Err(CheckError::DuplicateVariable(param.clone()));
            }
        }

        let enclosing_loop_depth = self.loop_depth;
        let enclosing_main = self.checking_main;
        let enclosing_return_contract = self.return_contract;
        let enclosing_visible_projection_states = self.visible_projection_states.clone();
        self.loop_depth = 0;
        self.checking_main = function.name == "std::main";
        self.return_contract = Some(function.return_contract);
        self.function_depth += 1;
        // Function locals must not leak into the next function.  Keep the
        // global symbol table available while checking this body, then retain
        // only updates to symbols that existed before entering the function.
        // Without this boundary two unrelated functions using the same local
        // name (for example `i`) were reported as DuplicateVariable.
        let enclosing_symbols = self.symbols.clone();
        let result = self.with_scope(|checker| {
            for (param, contract) in function.params.iter().zip(&function.param_contracts) {
                match contract.value_type {
                    Some(value_type) if contract.protection.is_some() => checker.symbols.insert(param.clone(), Symbol::Absolute {
                        kind: match contract.protection.unwrap() {
                            ProtectionLevel::Av => VariableKind::Av,
                            ProtectionLevel::Asv => VariableKind::Asv,
                            ProtectionLevel::Sasv => VariableKind::Sasv,
                        },
                        value_type,
                    }),
                    _ => {
                        // `anys` is dynamically contract-checked at the
                        // invocation boundary. Its concrete taint remains on
                        // the runtime value and public sinks still reject it.
                        checker.declare_vtime(param.clone(), contract.protection.unwrap_or(ProtectionLevel::Av));
                        None
                    }
                };
            }
            checker.check_statements(&function.body)
        });
        let mut restored_symbols = enclosing_symbols.clone();
        for (name, symbol) in &self.symbols {
            if enclosing_symbols.contains_key(name) {
                restored_symbols.insert(name.clone(), *symbol);
            }
        }
        self.symbols = restored_symbols;
        self.function_depth -= 1;
        self.loop_depth = enclosing_loop_depth;
        self.checking_main = enclosing_main;
        self.return_contract = enclosing_return_contract;
        self.visible_projection_states = enclosing_visible_projection_states;
        result
    }

    fn ensure_contract_accepts(
        &self,
        name: &str,
        actual: ExpressionInfo,
        contract: FunctionContract,
    ) -> Result<(), CheckError> {
        if let Some(expected) = contract.value_type {
            if !matches!(actual.value_type, DynamicType::VTime | DynamicType::None)
                && actual.value_type != DynamicType::Value(expected)
            {
                return Err(CheckError::TypeMismatch {
                    name: name.to_owned(),
                    expected,
                    actual: actual.reported_type(),
                });
            }
        }
        if let Some(expected) = contract.protection {
            if actual.protection != expected {
                return Err(CheckError::ProtectionMismatch {
                    name: name.to_owned(),
                    expected,
                    actual: actual.protection,
                });
            }
        }
        Ok(())
    }

    fn check_assignment(&mut self, assignment: &Assignment) -> Result<(), CheckError> {
        if self.is_vtime(&assignment.name) {
            let info = self.check_expression(&assignment.value)?;
            let list_alias = if assignment.operator == AssignmentOperator::Assign {
                self.expression_list_alias(&assignment.value)
            } else {
                None
            };
            let protection = if assignment.operator == AssignmentOperator::Assign {
                info.protection
            } else {
                self.vtime_protection(&assignment.name)
                    .unwrap()
                    .max(info.protection)
            };
            self.update_vtime(&assignment.name, protection);
            self.update_vtime_alias(&assignment.name, list_alias);
            return Ok(());
        }

        let Some(symbol) = self.symbols.get(&assignment.name).copied() else {
            return Err(CheckError::UnknownVariable(assignment.name.clone()));
        };

        let Symbol::Absolute { kind, value_type } = symbol else {
            return Err(CheckError::InvalidAssignmentTarget(assignment.name.clone()));
        };

        let target_protection = kind.protection();
        let actual = self.check_expression(&assignment.value)?;
        self.ensure_assignable(&assignment.name, actual, value_type, target_protection)?;

        match assignment.operator {
            AssignmentOperator::Assign => Ok(()),
            AssignmentOperator::AddAssign
            | AssignmentOperator::SubAssign
            | AssignmentOperator::MulAssign
            | AssignmentOperator::DivAssign
            | AssignmentOperator::RemAssign => {
                if kind != VariableKind::Av {
                    return Err(CheckError::InvalidAssignmentTarget(assignment.name.clone()));
                }
                if matches!(value_type, ValueType::Int | ValueType::Float) {
                    Ok(())
                } else {
                    Err(CheckError::InvalidOperation(format!(
                        "compound arithmetic assignment requires Int or Float, got {value_type}"
                    )))
                }
            }
        }
    }

    fn check_info_assignment(&mut self, assignment: &InfoAssignment) -> Result<(), CheckError> {
        self.require_av_str_target(&assignment.type_target)?;
        self.require_av_str_target(&assignment.protection_target)?;
        if self.is_vtime(&assignment.source)
            || !matches!(
                self.symbols.get(&assignment.source),
                Some(Symbol::Absolute { .. })
            )
        {
            return Err(CheckError::UnknownVariable(assignment.source.clone()));
        }
        Ok(())
    }

    fn check_add_to_list(
        &mut self,
        list_name: &str,
        element: &ListElement,
    ) -> Result<(), CheckError> {
        if self.is_vtime(list_name) {
            let info = self.check_list_element(element)?;
            let protection = self
                .vtime_protection(list_name)
                .unwrap_or(ProtectionLevel::Av)
                .max(info.protection);
            self.update_vtime(list_name, protection);
            if let Some(list_alias) = self.vtime_list_alias(list_name) {
                self.raise_list_alias_protection(&list_alias, protection);
            }
            return Ok(());
        }

        if !matches!(self.symbols.get(list_name), Some(Symbol::List { .. })) {
            return Err(CheckError::InvalidAssignmentTarget(list_name.to_owned()));
        }
        let info = self.check_list_element(element)?;
        self.raise_list_alias_protection(list_name, info.protection);
        Ok(())
    }

    fn check_set_list_element(
        &mut self,
        list_name: &str,
        index: &Expression,
        element: &ListElement,
    ) -> Result<(), CheckError> {
        let index = self.check_expression(index)?;
        if !matches!(
            index.value_type,
            DynamicType::Value(ValueType::Int) | DynamicType::VTime
        ) {
            return Err(CheckError::InvalidOperation(
                "set(list, index, value) requires List and Int".to_owned(),
            ));
        }

        if self.is_vtime(list_name) {
            let info = self.check_list_element(element)?;
            let protection = self
                .vtime_protection(list_name)
                .unwrap_or(ProtectionLevel::Av)
                .max(info.protection);
            self.update_vtime(list_name, protection);
            if let Some(list_alias) = self.vtime_list_alias(list_name) {
                self.raise_list_alias_protection(&list_alias, protection);
            }
            return Ok(());
        }

        if !matches!(self.symbols.get(list_name), Some(Symbol::List { .. })) {
            return Err(CheckError::InvalidAssignmentTarget(list_name.to_owned()));
        }
        let info = self.check_list_element(element)?;
        self.raise_list_alias_protection(list_name, info.protection);
        Ok(())
    }

    fn check_secretup(&mut self, name: &str) -> Result<(), CheckError> {
        if self.is_vtime(name) {
            return Err(CheckError::InvalidAssignmentTarget(name.to_owned()));
        }

        if self.visible_projection_state(name) != VisibleProjectionState::Clear {
            return Err(CheckError::InvalidOperation(format!(
                "cannot secretup `{name}` while its visible projection is active; call secret::SET_VISIBLE_NONE first"
            )));
        }

        let Some(symbol) = self.symbols.get_mut(name) else {
            return Err(CheckError::UnknownVariable(name.to_owned()));
        };

        let Symbol::Absolute { kind, .. } = symbol else {
            return Err(CheckError::InvalidAssignmentTarget(name.to_owned()));
        };

        *kind = match *kind {
            VariableKind::Av => VariableKind::Asv,
            VariableKind::Asv => VariableKind::Sasv,
            VariableKind::Sasv => return Err(CheckError::InvalidAssignmentTarget(name.to_owned())),
        };
        self.visible_projection_states
            .insert(name.to_owned(), VisibleProjectionState::Clear);
        Ok(())
    }

    fn check_out(&mut self, expression: &Expression) -> Result<(), CheckError> {
        self.check_public_external(expression)
    }

    fn check_public_external(&mut self, expression: &Expression) -> Result<(), CheckError> {
        let info = self.check_expression(expression)?;
        if info.protection != ProtectionLevel::Av {
            return Err(CheckError::SecretExpressionDenied(format!(
                "{expression:?}"
            )));
        }
        Ok(())
    }

    fn require_av_str_target(&self, name: &str) -> Result<(), CheckError> {
        if self.is_vtime(name) {
            return Err(CheckError::InvalidAssignmentTarget(name.to_owned()));
        }

        match self.symbols.get(name) {
            Some(Symbol::Absolute {
                kind: VariableKind::Av,
                value_type: ValueType::Str,
            }) => Ok(()),
            Some(_) => Err(CheckError::InvalidAssignmentTarget(name.to_owned())),
            None => Err(CheckError::UnknownVariable(name.to_owned())),
        }
    }

    fn check_if(&mut self, if_statement: &IfStatement) -> Result<(), CheckError> {
        self.require_bool(&if_statement.condition)?;
        let incoming = self.visible_projection_states.clone();
        let mut exits = Vec::new();

        self.visible_projection_states = incoming.clone();
        self.with_scope(|checker| checker.check_statements(&if_statement.body))?;
        exits.push(self.visible_projection_states.clone());
        for branch in &if_statement.else_if_branches {
            self.require_bool(&branch.condition)?;
            self.visible_projection_states = incoming.clone();
            self.with_scope(|checker| checker.check_statements(&branch.body))?;
            exits.push(self.visible_projection_states.clone());
        }
        if let Some(body) = &if_statement.else_body {
            self.visible_projection_states = incoming.clone();
            self.with_scope(|checker| checker.check_statements(body))?;
            exits.push(self.visible_projection_states.clone());
        } else {
            // The condition may be false, so the path which skips the whole
            // if-statement must participate in the merge.
            exits.push(incoming);
        }
        self.merge_visible_projection_states(&exits);
        Ok(())
    }

    /// Validate the deliberately tiny `secret::AUTO_VISIBLE_FLAG` red zone.
    ///
    /// Secret values may influence only a control-flow decision here.  The
    /// only state which can leave the zone is the public boolean `VISIBLE`;
    /// arbitrary statements, calls, output, loops and returns are rejected.
    fn check_secret_visible_block(
        &mut self,
        source: &Expression,
        body: &[Statement],
        value_type: ValueType,
        bounds: Option<(i64, i64)>,
    ) -> Result<(), CheckError> {
        if self.function_depth == 0 && self.thread_depth == 0 {
            return Err(CheckError::InvalidOperation(
                "secret red zone must be inside a function or thread body".to_owned(),
            ));
        }
        let source_info = self.check_expression(source)?;
        if source_info.protection != ProtectionLevel::Asv {
            return Err(CheckError::SecretExpressionDenied(
                "secret red zone source must be ASV".to_owned(),
            ));
        }
        let Some(source_name) = expression_variable_name(source) else {
            return Err(CheckError::InvalidOperation(
                "secret red zone source must be a variable".to_owned(),
            ));
        };
        if !self.check_secret_visible_statements(body, value_type, bounds)? {
            return Err(CheckError::InvalidOperation(
                "secret red zone must assign VISIBLE on every path".to_owned(),
            ));
        }
        self.visible_projection_states
            .insert(source_name.to_owned(), if value_type == ValueType::Int {
                VisibleProjectionState::ActiveInt
            } else {
                VisibleProjectionState::ActiveFlag
            });
        Ok(())
    }

    /// Returns whether every path through `statements` assigns `VISIBLE`.
    fn check_secret_visible_statements(
        &mut self,
        statements: &[Statement],
        value_type: ValueType,
        bounds: Option<(i64, i64)>,
    ) -> Result<bool, CheckError> {
        let mut definitely_visible = false;
        for statement in statements {
            let assigned = match statement {
                Statement::Assignment(assignment)
                    if assignment.name == "VISIBLE"
                        && assignment.operator == AssignmentOperator::Assign =>
                {
                    if !secret_visible_expression_is_pure(&assignment.value) {
                        return Err(CheckError::InvalidOperation(
                            "red zone expressions cannot call functions or read input".to_owned(),
                        ));
                    }
                    let info = self.check_expression(&assignment.value)?;
                    if info.protection != ProtectionLevel::Av {
                        return Err(CheckError::SecretExpressionDenied(
                            "VISIBLE must be assigned a public value".to_owned(),
                        ));
                    }
                    if info.value_type != DynamicType::Value(value_type)
                        && info.value_type != DynamicType::VTime
                    {
                        return Err(CheckError::TypeMismatch {
                            name: "VISIBLE".to_owned(),
                            expected: value_type,
                            actual: info.reported_type(),
                        });
                    }
                    if let Some((min, max)) = bounds {
                        if let Some(value) = integer_literal_value(&assignment.value) {
                            if value < min || value > max {
                                return Err(CheckError::InvalidOperation("VISIBLE integer is outside the declared range".to_owned()));
                            }
                        }
                    }
                    true
                }
                Statement::Assignment(_) => {
                    return Err(CheckError::InvalidOperation(
                        "red zone may assign only VISIBLE".to_owned(),
                    ));
                }
                Statement::If(if_statement) => {
                    self.check_secret_visible_condition(&if_statement.condition)?;
                    let then_visible = self.check_secret_visible_statements(&if_statement.body, value_type, bounds)?;
                    let mut branches_visible = then_visible;
                    for branch in &if_statement.else_if_branches {
                        self.check_secret_visible_condition(&branch.condition)?;
                        branches_visible &= self.check_secret_visible_statements(&branch.body, value_type, bounds)?;
                    }
                    let else_visible = if let Some(body) = &if_statement.else_body {
                        self.check_secret_visible_statements(body, value_type, bounds)?
                    } else {
                        false
                    };
                    branches_visible && else_visible
                }
                Statement::TimedIf(if_statement) => {
                    self.check_timed_visible_if(if_statement, value_type, bounds)?
                }
                Statement::Match(match_statement) => {
                    let value = self.check_expression(&match_statement.value)?;
                    let mut branches_visible = !match_statement.cases.is_empty();
                    for case in &match_statement.cases {
                        for pattern in &case.patterns {
                            match pattern {
                                MatchPattern::Value(pattern) => {
                                    self.check_binary_expression(
                                        &match_statement.value,
                                        BinaryOperator::Equal,
                                        pattern,
                                    )?;
                                }
                                MatchPattern::InclusiveRange { start, end } => {
                                    self.check_binary_expression(
                                        &match_statement.value,
                                        BinaryOperator::GreaterEqual,
                                        start,
                                    )?;
                                    self.check_binary_expression(
                                        &match_statement.value,
                                        BinaryOperator::LessEqual,
                                        end,
                                    )?;
                                }
                            }
                        }
                        branches_visible &= self.check_secret_visible_statements(&case.body, value_type, bounds)?;
                    }
                    let default_visible = if let Some(body) = &match_statement.default_body {
                        self.check_secret_visible_statements(body, value_type, bounds)?
                    } else {
                        false
                    };
                    let _ = value;
                    branches_visible && default_visible
                }
                _ => {
                    return Err(CheckError::InvalidOperation(
                        "red zone permits only if/match/TIMED_IF and VISIBLE assignment".to_owned(),
                    ));
                }
            };
            definitely_visible |= assigned;
        }
        Ok(definitely_visible)
    }

    fn check_timed_visible_if(&mut self, if_statement: &IfStatement, value_type: ValueType, bounds: Option<(i64, i64)>) -> Result<bool, CheckError> {
        if if_statement.else_body.is_none() {
            return Err(CheckError::InvalidOperation(
                "TIMED_IF requires an else branch".to_owned(),
            ));
        }
        self.check_timed_visible_condition(&if_statement.condition)?;
        let mut branches_visible = self.check_timed_visible_statements(&if_statement.body, value_type, bounds)?;
        for branch in &if_statement.else_if_branches {
            self.check_timed_visible_condition(&branch.condition)?;
            branches_visible &= self.check_timed_visible_statements(&branch.body, value_type, bounds)?;
        }
        branches_visible &= self.check_timed_visible_statements(
            if_statement.else_body.as_deref().expect("checked above"),
            value_type,
            bounds,
        )?;
        Ok(branches_visible)
    }

    fn check_timed_visible_condition(&mut self, expression: &Expression) -> Result<(), CheckError> {
        self.check_secret_visible_condition(expression)?;
        let info = self.check_expression(expression)?;
        if info.value_type != DynamicType::Value(ValueType::Bool) {
            return Err(CheckError::TypeMismatch {
                name: "TIMED_IF condition".to_owned(),
                expected: ValueType::Bool,
                actual: info.reported_type(),
            });
        }
        Ok(())
    }

    /// TIMED_IF bodies must be data-free apart from the public VISIBLE sink;
    /// in particular, an ordinary nested branch would reintroduce a timing
    /// choice inside an otherwise aligned region.
    fn check_timed_visible_statements(
        &mut self,
        statements: &[Statement],
        value_type: ValueType,
        bounds: Option<(i64, i64)>,
    ) -> Result<bool, CheckError> {
        let mut definitely_visible = false;
        for statement in statements {
            let assigned = match statement {
                Statement::Assignment(assignment)
                    if assignment.name == "VISIBLE"
                        && assignment.operator == AssignmentOperator::Assign =>
                {
                    if !secret_visible_expression_is_pure(&assignment.value) {
                        return Err(CheckError::InvalidOperation(
                            "TIMED_IF expressions cannot call functions or read input".to_owned(),
                        ));
                    }
                    let info = self.check_expression(&assignment.value)?;
                    if info.protection != ProtectionLevel::Av {
                        return Err(CheckError::SecretExpressionDenied(
                            "VISIBLE must be assigned a public value".to_owned(),
                        ));
                    }
                    if info.value_type != DynamicType::Value(value_type)
                        && info.value_type != DynamicType::VTime
                    {
                        return Err(CheckError::TypeMismatch {
                            name: "VISIBLE".to_owned(),
                            expected: value_type,
                            actual: info.reported_type(),
                        });
                    }
                    if let Some((min, max)) = bounds {
                        if let Some(value) = integer_literal_value(&assignment.value) {
                            if value < min || value > max {
                                return Err(CheckError::InvalidOperation("VISIBLE integer is outside the declared range".to_owned()));
                            }
                        }
                    }
                    true
                }
                Statement::TimedIf(if_statement) => self.check_timed_visible_if(if_statement, value_type, bounds)?,
                _ => {
                    return Err(CheckError::InvalidOperation(
                        "TIMED_IF branches may contain only VISIBLE assignments or nested TIMED_IF"
                            .to_owned(),
                    ));
                }
            };
            definitely_visible |= assigned;
        }
        Ok(definitely_visible)
    }

    fn check_secret_visible_condition(&mut self, expression: &Expression) -> Result<(), CheckError> {
        if !secret_visible_expression_is_pure(expression) {
            return Err(CheckError::InvalidOperation(
                "red zone expressions cannot call functions or read input".to_owned(),
            ));
        }
        let info = self.check_expression(expression)?;
        if !matches!(
            info.value_type,
            DynamicType::Value(ValueType::Bool) | DynamicType::VTime
        ) {
            return Err(CheckError::TypeMismatch {
                name: "secret red zone condition".to_owned(),
                expected: ValueType::Bool,
                actual: info.reported_type(),
            });
        }
        Ok(())
    }

    fn check_while(&mut self, while_statement: &WhileStatement) -> Result<(), CheckError> {
        let limit = self.check_expression(&while_statement.limit)?;
        if limit.protection != ProtectionLevel::Av {
            return Err(CheckError::SecretExpressionDenied("while limit".to_owned()));
        }
        if !matches!(
            limit.value_type,
            DynamicType::Value(ValueType::Int) | DynamicType::VTime
        ) {
            return Err(CheckError::TypeMismatch {
                name: "while limit".to_owned(),
                expected: ValueType::Int,
                actual: limit.reported_type(),
            });
        }
        if let Some(limit) = integer_literal_value(&while_statement.limit) {
            if limit < -1 {
                return Err(CheckError::InvalidLoopLimit(limit));
            }
        }
        self.require_bool(&while_statement.condition)?;
        let incoming = self.visible_projection_states.clone();
        let mut exits = vec![incoming.clone()];
        self.loop_depth += 1;
        self.visible_projection_states = incoming.clone();
        let result = self.with_scope(|checker| checker.check_statements(&while_statement.body));
        self.loop_depth -= 1;
        result?;
        exits.push(self.visible_projection_states.clone());
        if let Some(body) = &while_statement.limit_body {
            self.visible_projection_states = incoming.clone();
            self.with_scope(|checker| checker.check_statements(body))?;
            exits.push(self.visible_projection_states.clone());
        }
        if let Some(body) = &while_statement.else_body {
            self.visible_projection_states = incoming.clone();
            self.with_scope(|checker| checker.check_statements(body))?;
            exits.push(self.visible_projection_states.clone());
        }
        self.merge_visible_projection_states(&exits);
        Ok(())
    }

    fn check_match(&mut self, match_statement: &MatchStatement) -> Result<(), CheckError> {
        let value_info = self.check_expression(&match_statement.value)?;
        if value_info.protection != ProtectionLevel::Av {
            return Err(CheckError::SecretExpressionDenied("match value".to_owned()));
        }
        let incoming = self.visible_projection_states.clone();
        let mut exits = Vec::new();
        let mut previous_patterns: Vec<&MatchPattern> = Vec::new();
        for case in &match_statement.cases {
            for pattern in &case.patterns {
                if let MatchPattern::InclusiveRange { start, end } = pattern {
                    if static_range_is_empty(start, end) {
                        return Err(CheckError::InvalidMatchRange);
                    }
                }
                if previous_patterns
                    .iter()
                    .any(|previous| match_patterns_overlap(previous, pattern))
                {
                    return Err(CheckError::OverlappingMatchPattern);
                }
                previous_patterns.push(pattern);
                match pattern {
                    MatchPattern::Value(value) => {
                        let comparison = self.check_binary_expression(
                            &match_statement.value,
                            BinaryOperator::Equal,
                            value,
                        )?;
                        if comparison.protection != ProtectionLevel::Av {
                            return Err(CheckError::SecretExpressionDenied("match pattern".to_owned()));
                        }
                    }
                    MatchPattern::InclusiveRange { start, end } => {
                        let lower = self.check_binary_expression(
                            &match_statement.value,
                            BinaryOperator::GreaterEqual,
                            start,
                        )?;
                        let upper = self.check_binary_expression(
                            &match_statement.value,
                            BinaryOperator::LessEqual,
                            end,
                        )?;
                        if lower.protection != ProtectionLevel::Av || upper.protection != ProtectionLevel::Av {
                            return Err(CheckError::SecretExpressionDenied("match pattern".to_owned()));
                        }
                    }
                }
            }
            self.visible_projection_states = incoming.clone();
            self.with_scope(|checker| checker.check_statements(&case.body))?;
            exits.push(self.visible_projection_states.clone());
        }
        if let Some(body) = &match_statement.default_body {
            self.visible_projection_states = incoming.clone();
            self.with_scope(|checker| checker.check_statements(body))?;
            exits.push(self.visible_projection_states.clone());
        } else {
            exits.push(incoming);
        }
        self.merge_visible_projection_states(&exits);
        Ok(())
    }

    fn check_pick(&mut self, pick_statement: &PickStatement) -> Result<(), CheckError> {
        self.require_base_export("pick")?;
        validate_variable_name(&pick_statement.item_name)?;
        if self.name_exists(&pick_statement.item_name)
            || self.functions.contains_key(&pick_statement.item_name)
        {
            return Err(CheckError::DuplicateVariable(
                pick_statement.item_name.clone(),
            ));
        }
        let incoming = self.visible_projection_states.clone();
        let value_info = self.check_expression(&pick_statement.value)?;
        if value_info.protection != ProtectionLevel::Av {
            return Err(CheckError::SecretExpressionDenied("pick source".to_owned()));
        }
        if !matches!(
            value_info.value_type,
            DynamicType::Value(ValueType::Str | ValueType::Bytes | ValueType::List)
                | DynamicType::VTime
        ) {
            return Err(CheckError::InvalidOperation(format!(
                "pick requires Str, Bytes, List, or VTime, got {value_info}"
            )));
        }
        self.loop_depth += 1;
        self.visible_projection_states = incoming.clone();
        let result = self.with_scope(|checker| {
            checker.declare_vtime(pick_statement.item_name.clone(), value_info.protection);
            checker.check_statements(&pick_statement.body)
        });
        self.loop_depth -= 1;
        result?;
        self.merge_visible_projection_states(&[incoming, self.visible_projection_states.clone()]);
        Ok(())
    }

    fn require_bool(&mut self, expression: &Expression) -> Result<(), CheckError> {
        let actual = self.check_expression(expression)?;
        if actual.protection != ProtectionLevel::Av {
            return Err(CheckError::SecretExpressionDenied("condition".to_owned()));
        }
        if matches!(
            actual.value_type,
            DynamicType::Value(ValueType::Bool) | DynamicType::VTime
        ) {
            Ok(())
        } else {
            Err(CheckError::TypeMismatch {
                name: "condition".to_owned(),
                expected: ValueType::Bool,
                actual: actual.reported_type(),
            })
        }
    }

    fn check_expression(&mut self, expression: &Expression) -> Result<ExpressionInfo, CheckError> {
        match expression {
            Expression::Literal(value) => Ok(ExpressionInfo::value(
                value.value_type(),
                ProtectionLevel::Av,
            )),
            Expression::ListLiteral(elements) => {
                let mut protection = ProtectionLevel::Av;
                for element in elements {
                    let info = self.check_list_element(element)?;
                    protection = protection.max(info.protection);
                }
                Ok(ExpressionInfo::value(ValueType::List, protection))
            }
            Expression::None => Ok(ExpressionInfo {
                value_type: DynamicType::None,
                protection: ProtectionLevel::Av,
            }),
            Expression::Input => Ok(ExpressionInfo {
                value_type: DynamicType::Input,
                protection: ProtectionLevel::Av,
            }),
            Expression::NamedInput(_) => Ok(ExpressionInfo {
                value_type: DynamicType::Input,
                protection: ProtectionLevel::Av,
            }),
            Expression::SecretInput => Ok(ExpressionInfo {
                value_type: DynamicType::SecretInput,
                protection: ProtectionLevel::Asv,
            }),
            Expression::Unpack(inner) => self.check_expression(inner),
            Expression::Variable(name) => self.check_variable_reference(name),
            Expression::Call { name, args, arg_names } => self.check_call(name, args, arg_names),
            Expression::Index { target, index } => self.check_index(target, index),
            Expression::Slice {
                target,
                start,
                end,
                step,
            } => self.check_slice(target, start.as_deref(), end.as_deref(), step.as_deref()),
            Expression::Grouped(inner) => self.check_expression(inner),
            Expression::SelfCheck(name) => {
                if self.is_vtime(name) {
                    return Err(CheckError::InvalidOperation(
                        "`=self=` is only available for absolute variables".to_owned(),
                    ));
                }

                let Some(symbol) = self.symbols.get(name) else {
                    return Err(CheckError::UnknownVariable(name.clone()));
                };
                let Symbol::Absolute { kind, .. } = symbol else {
                    return Err(CheckError::InvalidOperation(
                        "`=self=` is only available for absolute variables".to_owned(),
                    ));
                };
                if *kind != VariableKind::Av {
                    return Err(CheckError::SecretExpressionDenied(name.clone()));
                }
                Ok(ExpressionInfo::value(ValueType::Bool, ProtectionLevel::Av))
            }
            Expression::Unary {
                operator,
                expression,
            } => {
                let inner = self.check_expression(expression)?;
                match operator {
                    UnaryOperator::FromEnd
                        if matches!(inner.value_type, DynamicType::Value(ValueType::Int) | DynamicType::VTime) =>
                    {
                        Ok(ExpressionInfo { value_type: DynamicType::VTime, protection: inner.protection })
                    }
                    UnaryOperator::Negate
                        if matches!(
                            inner.value_type,
                            DynamicType::Value(ValueType::Int | ValueType::Float)
                                | DynamicType::VTime
                        ) =>
                    {
                        Ok(inner)
                    }
                    UnaryOperator::Not
                        if matches!(
                            inner.value_type,
                            DynamicType::Value(ValueType::Bool) | DynamicType::VTime
                        ) =>
                    {
                        Ok(ExpressionInfo::value(ValueType::Bool, inner.protection))
                    }
                    _ => Err(CheckError::InvalidOperation(format!(
                        "invalid unary operation for {inner}"
                    ))),
                }
            }
            Expression::Binary {
                left,
                operator,
                right,
            } => self.check_binary_expression(left, *operator, right),
        }
    }

    fn check_call(
        &mut self,
        name: &str,
        args: &[Expression],
        arg_names: &[Option<String>],
    ) -> Result<ExpressionInfo, CheckError> {
        if arg_names.len() != args.len() {
            return Err(CheckError::InvalidOperation(format!(
                "call `{name}` has malformed named-argument metadata"
            )));
        }
        let resolved_name = self.resolve_call_name(name)?;
        let name = resolved_name.as_str();
        if is_base_export(name) {
            self.require_base_export(name)?;
        }
        let has_named_arguments = arg_names.iter().any(Option::is_some);
        if has_named_arguments && !self.functions.contains_key(name) {
            return Err(CheckError::InvalidOperation(format!(
                "{name} does not expose named parameters"
            )));
        }

        match name {
            "__decorator_begin" => {
                if args.len() != 3 {
                    return Err(CheckError::WrongArgumentCount { name: name.to_owned(), expected: 3, actual: args.len() });
                }
                let target = self.check_expression(&args[0])?;
                let arguments = self.check_expression(&args[1])?;
                let display_name = self.check_expression(&args[2])?;
                if !matches!(target.value_type, DynamicType::Value(ValueType::Str) | DynamicType::VTime)
                    || target.protection != ProtectionLevel::Av
                    || !matches!(arguments.value_type, DynamicType::Value(ValueType::List) | DynamicType::VTime)
                    || !matches!(display_name.value_type, DynamicType::Value(ValueType::Str) | DynamicType::VTime)
                    || display_name.protection != ProtectionLevel::Av
                {
                    return Err(CheckError::InvalidOperation("decorator begin requires an internal name, a List of arguments, and a public display name".to_owned()));
                }
                return Ok(ExpressionInfo::value(ValueType::Int, ProtectionLevel::Av));
            }
            "__decorator_step" | "__decorator_done" | "__decorator_end" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount { name: name.to_owned(), expected: 1, actual: args.len() });
                }
                let state = self.check_expression(&args[0])?;
                if !matches!(state.value_type, DynamicType::Value(ValueType::Int) | DynamicType::VTime)
                    || state.protection != ProtectionLevel::Av
                {
                    return Err(CheckError::InvalidOperation("decorator state ID must be public Int".to_owned()));
                }
                if name == "__decorator_end" {
                    return Ok(ExpressionInfo { value_type: DynamicType::VTime, protection: ProtectionLevel::Av });
                }
                let value_type = if name == "__decorator_step" { ValueType::Dict } else { ValueType::Bool };
                return Ok(ExpressionInfo::value(value_type, ProtectionLevel::Av));
            }
            "__decorator_result" => {
                if args.len() != 3 {
                    return Err(CheckError::WrongArgumentCount { name: name.to_owned(), expected: 3, actual: args.len() });
                }
                let state = self.check_expression(&args[0])?;
                let type_name = self.check_expression(&args[1])?;
                let values = self.check_expression(&args[2])?;
                if !matches!(state.value_type, DynamicType::Value(ValueType::Int) | DynamicType::VTime)
                    || state.protection != ProtectionLevel::Av
                    || !matches!(type_name.value_type, DynamicType::Value(ValueType::Str) | DynamicType::VTime)
                    || type_name.protection != ProtectionLevel::Av
                    || !matches!(values.value_type, DynamicType::Value(ValueType::List) | DynamicType::VTime)
                {
                    return Err(CheckError::InvalidOperation("decorator result requires a public state ID, public return type, and argument List".to_owned()));
                }
                let value_type = match &args[1] {
                    Expression::Literal(Value::Str(value)) => match value.as_str() {
                        "Int" => ValueType::Int,
                        "Float" => ValueType::Float,
                        "Bool" => ValueType::Bool,
                        "Str" => ValueType::Str,
                        "Bytes" => ValueType::Bytes,
                        "Json" => ValueType::Json,
                        "List" => ValueType::List,
                        "Dict" => ValueType::Dict,
                        _ => return Ok(ExpressionInfo { value_type: DynamicType::VTime, protection: values.protection }),
                    },
                    _ => return Ok(ExpressionInfo { value_type: DynamicType::VTime, protection: values.protection }),
                };
                return Ok(ExpressionInfo::value(value_type, values.protection));
            }
            "raw_scope_leave" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                return self.check_expression(&args[0]);
            }
            "raw_malloc" | "raw_realloc" | "raw_load" | "raw_mark" | "raw_free" | "raw_where" | "raw_read"
            | "raw_write" | "raw_write_le" | "raw_call" | "raw_scope_enter" | "raw_scope_exit" => {
                let expected = match name {
                    "raw_malloc" | "raw_mark" | "raw_scope_enter" => 1,
                    "raw_realloc" => 2,
                    "raw_free" | "raw_scope_exit" => 0,
                    "raw_where" | "raw_call" => 2,
                    "raw_read" | "raw_write" => 3,
                    "raw_write_le" | "raw_load" => 4,
                    _ => unreachable!(),
                };
                if args.len() != expected {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected,
                        actual: args.len(),
                    });
                }
                let mut protection = ProtectionLevel::Av;
                for arg in args {
                    protection = protection.max(self.check_expression(arg)?.protection);
                }
                let value_type = match name {
                    "raw_malloc" | "raw_realloc" | "raw_load" => DynamicType::Value(ValueType::List),
                    "raw_mark" | "raw_write" | "raw_write_le" | "raw_scope_enter" => {
                        DynamicType::Value(ValueType::Bool)
                    }
                    "raw_free" | "raw_call" | "raw_scope_exit" => {
                        DynamicType::Value(ValueType::Int)
                    }
                    "raw_read" => DynamicType::Value(ValueType::Bytes),
                    "raw_where" => DynamicType::VTime,
                    _ => unreachable!(),
                };
                return Ok(ExpressionInfo {
                    value_type,
                    protection,
                });
            }
            "secret.READ_VISIBLE_FLAG" | "secret.READ_VISIBLE_INT" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let source = self.check_expression(&args[0])?;
                if source.protection != ProtectionLevel::Asv {
                    return Err(CheckError::SecretExpressionDenied(
                        "visible projection source must be ASV".to_owned(),
                    ));
                }
                if expression_variable_name(&args[0]).is_none() {
                    return Err(CheckError::InvalidOperation(
                        "visible projection source must be a variable".to_owned(),
                    ));
                }
                let expected = if name == "secret.READ_VISIBLE_INT" {
                    VisibleProjectionState::ActiveInt
                } else {
                    VisibleProjectionState::ActiveFlag
                };
                let source_name = expression_variable_name(&args[0]).expect("checked above");
                let state = self.visible_projection_state(source_name);
                if matches!(state, VisibleProjectionState::ActiveInt | VisibleProjectionState::ActiveFlag) && state != expected {
                    return Err(CheckError::InvalidOperation("visible projection reader has the wrong type".to_owned()));
                }
                return Ok(ExpressionInfo::value(if name == "secret.READ_VISIBLE_INT" { ValueType::Int } else { ValueType::Bool }, ProtectionLevel::Av));
            }
            "secret.SET_VISIBLE_NONE" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let source = self.check_expression(&args[0])?;
                if source.protection != ProtectionLevel::Asv {
                    return Err(CheckError::SecretExpressionDenied(
                        "visible projection source must be ASV".to_owned(),
                    ));
                }
                let Some(source_name) = expression_variable_name(&args[0]) else {
                    return Err(CheckError::InvalidOperation(
                        "visible projection source must be a variable".to_owned(),
                    ));
                };
                self.visible_projection_states
                    .insert(source_name.to_owned(), VisibleProjectionState::Clear);
                return Ok(ExpressionInfo::value(ValueType::Bool, ProtectionLevel::Av));
            }
            "net_connect" | "net_tls_connect" | "net_listen" | "net_udp_bind" | "net_accept" | "net_send"
            | "net_receive" | "net_udp_send_to" | "net_udp_receive_from" | "net_close" | "net_set_timeout" => {
                let expected = match name {
                    "net_connect" | "net_tls_connect" | "net_listen" | "net_udp_bind" | "net_send" | "net_receive" | "net_udp_receive_from" | "net_set_timeout" => 2,
                    "net_udp_send_to" => 4,
                    "net_accept" | "net_close" => 1,
                    _ => unreachable!(),
                };
                if args.len() != expected {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(), expected, actual: args.len(),
                    });
                }
                let checked = args.iter()
                    .map(|arg| self.check_expression(arg))
                    .collect::<Result<Vec<_>, _>>()?;
                let expected_types: &[ValueType] = match name {
                    "net_connect" | "net_tls_connect" | "net_listen" | "net_udp_bind" => &[ValueType::Str, ValueType::Int],
                    "net_accept" | "net_close" => &[ValueType::Int],
                    "net_send" => &[ValueType::Int, ValueType::Bytes],
                    "net_udp_send_to" => &[ValueType::Int, ValueType::Str, ValueType::Int, ValueType::Bytes],
                    "net_receive" | "net_set_timeout" => &[ValueType::Int, ValueType::Int],
                    "net_udp_receive_from" => &[ValueType::Int, ValueType::Int],
                    _ => unreachable!(),
                };
                for (index, (info, expected_type)) in checked.iter().zip(expected_types).enumerate() {
                    let type_ok = matches!(&info.value_type, DynamicType::Value(actual) if actual == expected_type)
                        || matches!(info.value_type, DynamicType::VTime);
                    if !type_ok {
                        return Err(CheckError::InvalidOperation(format!(
                            "{name} argument {} has an incompatible type", index + 1
                        )));
                    }
                    if info.protection != ProtectionLevel::Av {
                        return Err(CheckError::SecretExpressionDenied(format!(
                            "{name} accepts public arguments only"
                        )));
                    }
                }
                let value_type = match name {
                    "net_send" => ValueType::Int,
                    "net_receive" => ValueType::Bytes,
                    "net_udp_send_to" => ValueType::Int,
                    "net_udp_receive_from" => ValueType::List,
                    "net_close" | "net_set_timeout" => ValueType::Bool,
                    _ => ValueType::List,
                };
                return Ok(if matches!(name, "net_connect" | "net_tls_connect" | "net_listen" | "net_udp_bind" | "net_accept" | "net_udp_receive_from") {
                    ExpressionInfo { value_type: DynamicType::VTime, protection: ProtectionLevel::Av }
                } else {
                    ExpressionInfo::value(value_type, ProtectionLevel::Av)
                });
            }
            "windows_available"
            | "windows_load_library"
            | "windows_get_procedure"
            | "windows_create_callback"
            | "windows_next_callback"
            | "windows_destroy_callback"
            | "windows_call"
            | "windows_close_library"
            | "windows_retire_handle"
            | "windows_adopt_handle"
            | "windows_last_error"
            | "windows_utf16"
            | "windows_message_box"
            | "windows_create_window"
            | "windows_create_window_configured"
            | "windows_show_window"
            | "windows_destroy_window"
            | "windows_run_message_loop"
            | "windows_pump_messages"
            | "windows_next_event"
            | "windows_create_control"
            | "windows_set_window_text"
            | "windows_window_text"
            | "windows_move_window"
            | "windows_selection"
            | "windows_set_selection"
            | "windows_replace_selection"
            | "windows_line_count"
            | "windows_set_text_color"
            | "windows_set_background_color"
            | "windows_set_text_bold"
            | "windows_set_text_font"
            | "windows_run_process"
            | "windows_start_process"
            | "windows_start_interactive_process"
            | "windows_write_process_stdin"
            | "windows_close_process_stdin"
            | "windows_poll_process"
            | "windows_wait_process"
            | "windows_terminate_process"
            | "windows_open_file_dialog"
            | "windows_save_file_dialog"
            | "windows_create_menu"
            | "windows_append_menu_item"
            | "windows_append_submenu"
            | "windows_append_menu_separator"
            | "windows_set_menu"
            | "windows_set_menu_item_enabled"
            | "windows_set_menu_item_checked"
            | "windows_destroy_menu"
            | "windows_wait_event"
            | "windows_load_icon"
            | "windows_load_resource_icon"
            | "windows_set_window_icon"
            | "windows_destroy_icon"
            | "windows_set_deferred_close"
            | "windows_set_timer"
            | "windows_kill_timer"
            | "windows_enable_window"
            | "windows_invalidate_window"
            | "windows_client_size"
            | "windows_set_minimum_size"
            | "windows_create_accelerators"
            | "windows_set_accelerators"
            | "windows_destroy_accelerators"
            | "windows_can_undo"
            | "windows_undo"
            | "windows_can_redo"
            | "windows_redo"
            | "windows_clear_history"
            | "windows_event_mask"
            | "windows_set_event_mask"
            | "windows_first_visible_line"
            | "windows_scroll_lines"
            | "windows_focus"
            | "windows_find_text" => {
                let expected = match name {
                    "windows_available"
                    | "windows_last_error"
                    | "windows_run_message_loop"
                    | "windows_pump_messages"
                    | "windows_next_event" => 0,
                    "windows_wait_event" => 0,
                    "windows_load_library"
                    | "windows_close_library"
                    | "windows_retire_handle"
                    | "windows_adopt_handle"
                    | "windows_utf16"
                    | "windows_show_window"
                    | "windows_destroy_window"
                    | "windows_window_text"
                    | "windows_selection"
                    | "windows_line_count"
                    | "windows_can_undo"
                    | "windows_undo"
                    | "windows_can_redo"
                    | "windows_redo"
                    | "windows_clear_history"
                    | "windows_event_mask"
                    | "windows_first_visible_line"
                    | "windows_focus"
                    | "windows_client_size"
                    | "windows_create_menu"
                    | "windows_append_menu_separator"
                    | "windows_destroy_menu"
                    | "windows_poll_process"
                    | "windows_wait_process"
                    | "windows_terminate_process"
                    | "windows_close_process_stdin" => 1,
                    "windows_next_callback" | "windows_destroy_callback" => 1,
                    "windows_destroy_icon"
                    | "windows_create_accelerators"
                    | "windows_destroy_accelerators" => 1,
                    "windows_call"
                    | "windows_create_callback"
                    | "windows_set_window_text"
                    | "windows_set_event_mask"
                    | "windows_scroll_lines"
                    | "windows_set_menu"
                    | "windows_write_process_stdin" => 2,
                    "windows_set_window_icon"
                    | "windows_set_deferred_close"
                    | "windows_kill_timer"
                    | "windows_enable_window"
                    | "windows_invalidate_window"
                    | "windows_set_accelerators" => 2,
                    "windows_message_box"
                    | "windows_create_window"
                    | "windows_set_selection"
                    | "windows_replace_selection"
                    | "windows_append_menu_item"
                    | "windows_append_submenu"
                    | "windows_set_menu_item_enabled"
                    | "windows_set_menu_item_checked"
                    | "windows_set_timer"
                    | "windows_set_minimum_size"
                    | "windows_start_interactive_process" => 3,
                    "windows_create_window_configured" => 7,
                    "windows_load_icon" | "windows_load_resource_icon" => 3,
                    "windows_get_procedure"
                    | "windows_set_text_color"
                    | "windows_set_background_color"
                    | "windows_set_text_bold"
                    | "windows_run_process"
                    | "windows_start_process" => 4,
                    "windows_set_text_font" => 5,
                    "windows_move_window" | "windows_find_text" => 6,
                    "windows_open_file_dialog" | "windows_save_file_dialog" => 7,
                    "windows_create_control" => 10,
                    _ => unreachable!(),
                };
                if args.len() != expected {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected,
                        actual: args.len(),
                    });
                }
                let mut protection = ProtectionLevel::Av;
                for arg in args {
                    protection = protection.max(self.check_expression(arg)?.protection);
                }
                if name == "windows_next_event"
                    || name == "windows_find_text"
                    || name == "windows_open_file_dialog"
                    || name == "windows_save_file_dialog"
                    || name == "windows_wait_event"
                    || name == "windows_next_callback"
                {
                    return Ok(ExpressionInfo {
                        value_type: DynamicType::VTime,
                        protection,
                    });
                }
                let value_type = match name {
                    "windows_available"
                    | "windows_close_library"
                    | "windows_retire_handle"
                    | "windows_show_window"
                    | "windows_destroy_window"
                    | "windows_pump_messages"
                    | "windows_set_window_text"
                    | "windows_move_window"
                    | "windows_set_selection"
                    | "windows_replace_selection"
                    | "windows_set_text_color"
                    | "windows_set_background_color"
                    | "windows_set_text_bold"
                    | "windows_set_text_font"
                    | "windows_can_undo"
                    | "windows_undo"
                    | "windows_can_redo"
                    | "windows_redo"
                    | "windows_clear_history"
                    | "windows_scroll_lines"
                    | "windows_focus"
                    | "windows_append_menu_item"
                    | "windows_append_submenu"
                    | "windows_append_menu_separator"
                    | "windows_set_menu"
                    | "windows_set_menu_item_enabled"
                    | "windows_set_menu_item_checked"
                    | "windows_destroy_menu" => ValueType::Bool,
                    "windows_destroy_callback" => ValueType::Bool,
                    "windows_set_window_icon"
                    | "windows_destroy_icon"
                    | "windows_set_deferred_close"
                    | "windows_set_timer"
                    | "windows_kill_timer"
                    | "windows_enable_window"
                    | "windows_invalidate_window"
                    | "windows_set_minimum_size"
                    | "windows_set_accelerators"
                    | "windows_destroy_accelerators"
                    | "windows_write_process_stdin"
                    | "windows_close_process_stdin" => ValueType::Bool,
                    "windows_get_procedure"
                    | "windows_create_callback"
                    | "windows_adopt_handle"
                    | "windows_selection"
                    | "windows_run_process"
                    | "windows_poll_process"
                    | "windows_wait_process"
                    | "windows_terminate_process" => ValueType::List,
                    "windows_client_size" => ValueType::List,
                    "windows_utf16" => ValueType::Bytes,
                    "windows_window_text" => ValueType::Str,
                    _ => ValueType::Int,
                };
                return Ok(ExpressionInfo::value(value_type, protection));
            }
            "sys_cwd" | "sys_os" | "sys_arch" | "sys_cpu_count" | "sys_path_separator"
            | "sys_hostname" | "sys_executable" | "sys_temp_dir" => {
                if !args.is_empty() {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 0,
                        actual: args.len(),
                    });
                }
                let value_type = if name == "sys_cpu_count" {
                    ValueType::Int
                } else {
                    ValueType::Str
                };
                return Ok(ExpressionInfo::value(value_type, ProtectionLevel::Av));
            }
            "sys_pid" => {
                if !args.is_empty() {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 0,
                        actual: args.len(),
                    });
                }
                return Ok(ExpressionInfo::value(ValueType::Int, ProtectionLevel::Av));
            }
            "sys_env" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let info = self.check_expression(&args[0])?;
                if !matches!(info.value_type, DynamicType::Value(ValueType::Str) | DynamicType::VTime) {
                    return Err(CheckError::InvalidOperation(
                        "sys::env(name) requires Str".to_owned(),
                    ));
                }
                if info.protection != ProtectionLevel::Av {
                    return Err(CheckError::SecretExpressionDenied(
                        "sys::env accepts a public name only".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo::value(ValueType::Str, ProtectionLevel::Av));
            }
            "timer_start" | "timer_stop" | "timer_elapsed" | "now_utc" => {
                if !args.is_empty() {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 0,
                        actual: args.len(),
                    });
                }
                let value_type = match name {
                    "timer_elapsed" => ValueType::Float,
                    "now_utc" => ValueType::List,
                    _ => ValueType::Bool,
                };
                return Ok(ExpressionInfo::value(value_type, ProtectionLevel::Av));
            }
            "data_getline" | "data_count" | "fs_read" | "fs_read_bytes" | "fs_write" | "fs_append" | "fs_write_bytes"
            | "fs_exists" | "fs_canonicalize" | "fs_remove" | "fs_mkdir" | "fs_copy" | "fs_list"
            | "fs_is_dir" | "fs_size" | "fs_rename" | "fs_remove_all" => {
                let expected = match name {
                    "data_getline" => 2,
                    "data_count" => 1,
                    "fs_read" | "fs_read_bytes" | "fs_exists" | "fs_canonicalize" | "fs_remove" | "fs_mkdir"
                    | "fs_list" | "fs_is_dir" | "fs_size" | "fs_remove_all" => 1,
                    "fs_write" | "fs_append" | "fs_write_bytes" => 2,
                    "fs_copy" | "fs_rename" => 2,
                    _ => unreachable!(),
                };
                if args.len() != expected {
                    return Err(CheckError::WrongArgumentCount { name: name.to_owned(), expected, actual: args.len() });
                }
                let index = if name == "data_getline" {
                    let info = self.check_expression(&args[0])?;
                    if !matches!(info.value_type, DynamicType::Value(ValueType::Int) | DynamicType::VTime) {
                        return Err(CheckError::InvalidOperation("data_getline(index, path) requires Int index".to_owned()));
                    }
                    Some(args[1].clone())
                } else {
                    None
                };
                let path = self.check_expression(index.as_ref().unwrap_or(&args[0]))?;
                if !matches!(path.value_type, DynamicType::Value(ValueType::Str) | DynamicType::VTime) {
                    return Err(CheckError::InvalidOperation(format!("{name}(path) requires Str")));
                }
                if name == "fs_rename" {
                    let target = self.check_expression(&args[1])?;
                    if !matches!(target.value_type, DynamicType::Value(ValueType::Str) | DynamicType::VTime) {
                        return Err(CheckError::InvalidOperation(format!("{name}(source, target) requires Str and Str")));
                    }
                }
                let value_type = match name {
                    "data_getline" => ValueType::Str,
                    "data_count" => ValueType::Int,
                    "fs_read" | "fs_canonicalize" => ValueType::Str,
                    "fs_read_bytes" => ValueType::Bytes,
                    "fs_list" => ValueType::List,
                    "fs_size" => ValueType::Int,
                    _ => ValueType::Bool,
                };
                return Ok(ExpressionInfo::value(value_type, ProtectionLevel::Av));
            }
            "process_run" => {
                if args.len() != 4 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 4,
                        actual: args.len(),
                    });
                }
                let expected_types = [ValueType::Str, ValueType::List, ValueType::Str, ValueType::Str];
                for (index, (argument, expected_type)) in args.iter().zip(expected_types).enumerate() {
                    let info = self.check_expression(argument)?;
                    let type_ok = matches!(info.value_type, DynamicType::Value(actual) if actual == expected_type)
                        || matches!(info.value_type, DynamicType::VTime);
                    if !type_ok {
                        return Err(CheckError::InvalidOperation(format!(
                            "process_run argument {} has an incompatible type",
                            index + 1
                        )));
                    }
                    if info.protection != ProtectionLevel::Av {
                        return Err(CheckError::SecretExpressionDenied(
                            "process_run accepts public arguments only".to_owned(),
                        ));
                    }
                }
                return Ok(ExpressionInfo::value(ValueType::List, ProtectionLevel::Av));
            }
            "sha1" | "sha256" | "sha512" | "sha3_384" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let argument = self.check_expression(&args[0])?;
                if !matches!(
                    argument.value_type,
                    DynamicType::Value(ValueType::Bytes) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(format!(
                        "{name}(value) requires Bytes"
                    )));
                }
                return Ok(ExpressionInfo::value(ValueType::Bytes, argument.protection));
            }
            "dict_new" | "dict_index_named" => {
                let expected = if name == "dict_new" { 1 } else { 2 };
                if args.len() != expected {
                    return Err(CheckError::WrongArgumentCount { name: name.to_owned(), expected, actual: args.len() });
                }
                for arg in args { self.check_expression(arg)?; }
                return Ok(if name == "dict_new" {
                    ExpressionInfo::value(ValueType::Dict, ProtectionLevel::Av)
                } else { ExpressionInfo { value_type: DynamicType::VTime, protection: ProtectionLevel::Av } });
            }
            "keypl" | "reserve" | "lock" | "unlock" | "lockIt" | "unlockIt" => {
                let expected = match name {
                    "lock" | "unlock" => 1,
                    "lockIt" | "unlockIt" => 2,
                    _ => 3,
                };
                if args.len() != expected {
                    return Err(CheckError::WrongArgumentCount { name: name.to_owned(), expected, actual: args.len() });
                }
                let target = self.check_expression(&args[0])?;
                if expression_variable_name(&args[0]).is_none() || !matches!(target.value_type,
                    DynamicType::Value(ValueType::Dict) | DynamicType::VTime) {
                    return Err(CheckError::InvalidOperation(format!("{name} requires a named Dict")));
                }
                if expected >= 2 {
                    let key = self.check_expression(&args[1])?;
                    if !matches!(key.value_type, DynamicType::Value(ValueType::Str | ValueType::Int | ValueType::Float) | DynamicType::VTime) {
                        return Err(CheckError::InvalidOperation("dict keys must be Str, Int, or Float".to_owned()));
                    }
                }
                if expected == 3 {
                    self.check_expression(&args[2])?;
                }
                return Ok(ExpressionInfo { value_type: DynamicType::None, protection: ProtectionLevel::Av });
            }
            "add" => {
                return Err(CheckError::InvalidOperation(
                    "add(list, value) is only valid as a statement".to_owned(),
                ));
            }
            "set" => {
                return Err(CheckError::InvalidOperation(
                    "set(list, index, value) is only valid as a statement".to_owned(),
                ));
            }
            "int" | "float" | "bool" | "str" | "bytes" | "json" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let arg = self.check_expression(&args[0])?;
                return Ok(ExpressionInfo::value(
                    conversion_type(name).unwrap(),
                    arg.protection,
                ));
            }
            "encode" => {
                if args.len() != 2 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(), expected: 2, actual: args.len(),
                    });
                }
                let target = self.check_expression(&args[0])?;
                let value = self.check_expression(&args[1])?;
                if !matches!(target.value_type, DynamicType::Value(ValueType::Str) | DynamicType::VTime) {
                    return Err(CheckError::InvalidOperation("encode target requires Str".to_owned()));
                }
                return Ok(ExpressionInfo {
                    value_type: DynamicType::VTime,
                    protection: target.protection.max(value.protection),
                });
            }
            "get" => {
                if args.len() != 2 && args.len() != 3 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 2,
                        actual: args.len(),
                    });
                }
                let list = self.check_expression(&args[0])?;
                let index = self.check_expression(&args[1])?;
                if !matches!(
                    list.value_type,
                    DynamicType::Value(ValueType::List | ValueType::Dict) | DynamicType::VTime
                ) || !matches!(
                    index.value_type,
                    DynamicType::Value(ValueType::Int | ValueType::Str | ValueType::Float) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "get(list, index) requires List and Int".to_owned(),
                    ));
                }
                let fallback_protection = if args.len() == 3 {
                    self.check_expression(&args[2])?.protection
                } else {
                    ProtectionLevel::Av
                };
                let protection = match list.value_type {
                    DynamicType::Value(ValueType::List | ValueType::Dict) => index.protection.max(fallback_protection),
                    _ => list.protection.max(index.protection).max(fallback_protection),
                };
                return Ok(ExpressionInfo { value_type: DynamicType::VTime, protection });
            }
            "del" => {
                if args.len() != 2 {
                    return Err(CheckError::WrongArgumentCount { name: name.to_owned(), expected: 2, actual: args.len() });
                }
                let list = self.check_expression(&args[0])?;
                let index = self.check_expression(&args[1])?;
                if expression_variable_name(&args[0]).is_none()
                    || !matches!(list.value_type, DynamicType::Value(ValueType::List) | DynamicType::VTime)
                    || !matches!(index.value_type, DynamicType::Value(ValueType::Int) | DynamicType::VTime) {
                    return Err(CheckError::InvalidOperation("del(list, index) requires a named List or VTime target and an index".to_owned()));
                }
                return Ok(ExpressionInfo { value_type: DynamicType::VTime, protection: list.protection.max(index.protection) });
            }
            "pop" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let list = self.check_expression(&args[0])?;
                if !matches!(
                    list.value_type,
                    DynamicType::Value(ValueType::List) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "pop(list) requires List".to_owned(),
                    ));
                }
                if expression_variable_name(&args[0]).is_none() {
                    return Err(CheckError::InvalidOperation(
                        "pop(list) requires a named List or VTime target".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo {
                    value_type: DynamicType::VTime,
                    protection: list.protection,
                });
            }
            "split" => {
                if args.len() != 2 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 2,
                        actual: args.len(),
                    });
                }
                let value = self.check_expression(&args[0])?;
                let separator = self.check_expression(&args[1])?;
                if !matches!(
                    value.value_type,
                    DynamicType::Value(ValueType::Str) | DynamicType::VTime
                ) || !matches!(
                    separator.value_type,
                    DynamicType::Value(ValueType::Str) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "split(value, separator) requires Str and Str".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo::value(
                    ValueType::List,
                    value.protection.max(separator.protection),
                ));
            }
            "len" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let value = self.check_expression(&args[0])?;
                if !matches!(
                    value.value_type,
                    DynamicType::Value(ValueType::Str | ValueType::Bytes | ValueType::List)
                        | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "len(value) requires Str, Bytes, List, or VTime".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo::value(ValueType::Int, value.protection));
            }
            "typeof" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(), expected: 1, actual: args.len(),
                    });
                }
                let value = self.check_expression(&args[0])?;
                return Ok(ExpressionInfo::value(ValueType::Str, value.protection));
            }
            "contains" => {
                if args.len() != 2 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 2,
                        actual: args.len(),
                    });
                }
                let value = self.check_expression(&args[0])?;
                let needle = self.check_expression(&args[1])?;
                if !matches!(
                    value.value_type,
                    DynamicType::Value(ValueType::Str) | DynamicType::VTime
                ) || !matches!(
                    needle.value_type,
                    DynamicType::Value(ValueType::Str) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "contains(value, needle) requires Str and Str".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo::value(
                    ValueType::Bool,
                    value.protection.max(needle.protection),
                ));
            }
            "join" => {
                if args.len() != 2 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 2,
                        actual: args.len(),
                    });
                }
                let values = self.check_expression(&args[0])?;
                let separator = self.check_expression(&args[1])?;
                if !matches!(
                    values.value_type,
                    DynamicType::Value(ValueType::List) | DynamicType::VTime
                ) || !matches!(
                    separator.value_type,
                    DynamicType::Value(ValueType::Str) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "join(values, separator) requires List and Str".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo::value(
                    ValueType::Str,
                    values.protection.max(separator.protection),
                ));
            }
            "ord" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let value = self.check_expression(&args[0])?;
                if !matches!(
                    value.value_type,
                    DynamicType::Value(ValueType::Str) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "ord(value) requires Str".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo::value(ValueType::Int, value.protection));
            }
            "char" => {
                if args.len() != 1 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 1,
                        actual: args.len(),
                    });
                }
                let value = self.check_expression(&args[0])?;
                if !matches!(
                    value.value_type,
                    DynamicType::Value(ValueType::Int) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "char(value) requires Int".to_owned(),
                    ));
                }
                return Ok(ExpressionInfo::value(ValueType::Str, value.protection));
            }
            "pow" => {
                if args.len() != 2 {
                    return Err(CheckError::WrongArgumentCount {
                        name: name.to_owned(),
                        expected: 2,
                        actual: args.len(),
                    });
                }
                let base = self.check_expression(&args[0])?;
                let exponent = self.check_expression(&args[1])?;
                if !matches!(
                    base.value_type,
                    DynamicType::Value(ValueType::Int | ValueType::Float) | DynamicType::VTime
                ) || !matches!(
                    exponent.value_type,
                    DynamicType::Value(ValueType::Int | ValueType::Float) | DynamicType::VTime
                ) {
                    return Err(CheckError::InvalidOperation(
                        "pow(base, exponent) requires Int/Float values".to_owned(),
                    ));
                }
                let value_type = match (base.value_type, exponent.value_type) {
                    (DynamicType::Value(base), DynamicType::Value(ValueType::Int)) => DynamicType::Value(base),
                    (DynamicType::Value(_), DynamicType::Value(ValueType::Float)) => DynamicType::Value(ValueType::Float),
                    _ => DynamicType::VTime,
                };
                return Ok(ExpressionInfo {
                    value_type,
                    protection: base.protection.max(exponent.protection),
                });
            }
            _ => {}
        }

        let Some(signature) = self.functions.get(name).cloned() else {
            return Err(CheckError::UnknownFunction(name.to_owned()));
        };
        if signature.params.len() != args.len() {
            return Err(CheckError::WrongArgumentCount {
                name: name.to_owned(),
                expected: signature.params.len(),
                actual: args.len(),
            });
        }
        for (index, label) in arg_names.iter().enumerate() {
            if let Some(label) = label {
                let expected = signature.param_names.get(index).ok_or_else(|| {
                    CheckError::InvalidOperation(format!(
                        "named argument `{label}` is out of range for `{name}`"
                    ))
                })?;
                if label != expected {
                    return Err(CheckError::InvalidOperation(format!(
                        "named argument `{label}` is out of order; parameter {} is `{expected}`",
                        index + 1
                    )));
                }
            }
        }
        let mut protection = ProtectionLevel::Av;
        for (arg, contract) in args.iter().zip(signature.params) {
            let actual = self.check_expression(arg)?;
            self.ensure_contract_accepts(name, actual, contract)?;
            protection = protection.max(actual.protection);
        }
        Ok(ExpressionInfo {
            value_type: signature.return_contract.value_type
                .map(DynamicType::Value)
                .unwrap_or(DynamicType::VTime),
            protection,
        })
    }

    fn resolve_call_name(&self, name: &str) -> Result<String, CheckError> {
        if let Some(symbol) = name.strip_prefix("std::") {
            if !is_base_export(symbol) {
                return Err(CheckError::UnknownFunction(name.to_owned()));
            }
            return Ok(symbol.to_owned());
        }

        if self.functions.contains_key(name) {
            return Ok(name.to_owned());
        }

        if is_base_export(name) {
            if self.require_std_prefix && !self.opened_namespaces.iter().any(|item| item == "std") {
                return Err(CheckError::StandardPrefixRequired(name.to_owned()));
            }
            return Ok(name.to_owned());
        }

        if name.contains("::") {
            return Ok(name.replace("::", "."));
        }

        let matches = self
            .opened_namespaces
            .iter()
            .filter(|namespace| namespace.as_str() != "std")
            .filter_map(|namespace| {
                let dotted = format!("{namespace}.{name}");
                let qualified = format!("{namespace}::{name}");
                if self.functions.contains_key(&dotted) {
                    Some(dotted)
                } else if self.functions.contains_key(&qualified) {
                    Some(qualified)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [] => Ok(name.to_owned()),
            [resolved] => Ok(resolved.clone()),
            _ => Err(CheckError::NamespaceConflict {
                symbol: name.to_owned(),
                namespaces: self.opened_namespaces.clone(),
            }),
        }
    }

    fn check_index(
        &mut self,
        target: &Expression,
        index: &Expression,
    ) -> Result<ExpressionInfo, CheckError> {
        let target = self.check_expression(target)?;
        let index = if matches!(target.value_type, DynamicType::Value(ValueType::Dict)) && matches!(index, Expression::Variable(_)) {
            ExpressionInfo::value(ValueType::Str, ProtectionLevel::Av)
        } else { self.check_expression(index)? };

        if !matches!(
            target.value_type,
            DynamicType::Value(ValueType::Str | ValueType::Bytes | ValueType::List | ValueType::Dict)
                | DynamicType::VTime
        ) {
            return Err(CheckError::InvalidOperation(format!(
                "index access requires Str, Bytes, List, or VTime, got {target}"
            )));
        }

        let valid_index = match target.value_type {
            DynamicType::Value(ValueType::Dict) | DynamicType::VTime => matches!(index.value_type, DynamicType::Value(ValueType::Str | ValueType::Int | ValueType::Float) | DynamicType::VTime),
            _ => matches!(index.value_type, DynamicType::Value(ValueType::Int) | DynamicType::VTime),
        };
        if !valid_index {
            return Err(CheckError::InvalidOperation(format!(
                "index must be Int or VTime, got {index}"
            )));
        }

        let protection = match target.value_type {
            // Lists and dictionaries carry independent labels on their
            // elements. The runtime checks the selected element's label;
            // propagating the aggregate container maximum here would reject
            // every public element merely because another element is secret.
            DynamicType::Value(ValueType::List | ValueType::Dict) => index.protection,
            _ => target.protection.max(index.protection),
        };
        Ok(ExpressionInfo { value_type: DynamicType::VTime, protection })
    }

    fn check_slice(
        &mut self,
        target: &Expression,
        start: Option<&Expression>,
        end: Option<&Expression>,
        step: Option<&Expression>,
    ) -> Result<ExpressionInfo, CheckError> {
        let target = self.check_expression(target)?;
        if !matches!(
            target.value_type,
            DynamicType::Value(ValueType::Str | ValueType::Bytes | ValueType::List)
                | DynamicType::VTime
        ) {
            return Err(CheckError::InvalidOperation(format!(
                "slice requires Str, Bytes, List, or VTime, got {target}"
            )));
        }

        let mut protection = target.protection;
        for bound in [start, end, step].into_iter().flatten() {
            let info = self.check_expression(bound)?;
            if !matches!(
                info.value_type,
                DynamicType::Value(ValueType::Int) | DynamicType::VTime
            ) {
                return Err(CheckError::InvalidOperation(format!(
                    "slice bounds must be Int or VTime, got {info}"
                )));
            }
            protection = protection.max(info.protection);
        }

        let value_type = match target.value_type {
            DynamicType::Value(ValueType::Str) => DynamicType::Value(ValueType::Str),
            DynamicType::Value(ValueType::Bytes) => DynamicType::Value(ValueType::Bytes),
            DynamicType::Value(ValueType::List) => DynamicType::Value(ValueType::List),
            DynamicType::VTime => DynamicType::VTime,
            _ => unreachable!("validated slice target type"),
        };

        Ok(ExpressionInfo {
            value_type,
            protection,
        })
    }

    fn check_variable_reference(&self, name: &str) -> Result<ExpressionInfo, CheckError> {
        if let Some(protection) = self.vtime_protection(name) {
            return Ok(ExpressionInfo {
                value_type: DynamicType::VTime,
                protection,
            });
        }
        match self.symbols.get(name) {
            Some(Symbol::Absolute { kind, value_type }) => {
                Ok(ExpressionInfo::value(*value_type, kind.protection()))
            }
            Some(Symbol::List { protection }) => {
                Ok(ExpressionInfo::value(ValueType::List, *protection))
            }
            Some(Symbol::Dict { protection }) => {
                Ok(ExpressionInfo::value(ValueType::Dict, *protection))
            }
            None => Err(CheckError::UnknownVariable(name.to_owned())),
        }
    }

    fn check_binary_expression(
        &mut self,
        left: &Expression,
        operator: BinaryOperator,
        right: &Expression,
    ) -> Result<ExpressionInfo, CheckError> {
        let left_info = self.check_expression(left)?;
        let right_info = self.check_expression(right)?;
        let protection = left_info.protection.max(right_info.protection);

        if matches!(left_info.value_type, DynamicType::VTime)
            || matches!(right_info.value_type, DynamicType::VTime)
        {
            return match operator {
                BinaryOperator::Equal
                | BinaryOperator::NotEqual
                | BinaryOperator::Greater
                | BinaryOperator::GreaterEqual
                | BinaryOperator::Less
                | BinaryOperator::LessEqual
                | BinaryOperator::And
                | BinaryOperator::Or => Ok(ExpressionInfo::value(ValueType::Bool, protection)),
                BinaryOperator::Add
                | BinaryOperator::Sub
                | BinaryOperator::Mul
                | BinaryOperator::Div
                | BinaryOperator::Rem
                | BinaryOperator::Pow => Ok(ExpressionInfo {
                    value_type: DynamicType::VTime,
                    protection,
                }),
            };
        }

        match operator {
            BinaryOperator::Pow => {
                if matches!(
                    left_info.value_type,
                    DynamicType::Value(ValueType::Int | ValueType::Float)
                ) && matches!(right_info.value_type, DynamicType::Value(ValueType::Int | ValueType::Float))
                {
                    Ok(ExpressionInfo {
                        value_type: if right_info.value_type == DynamicType::Value(ValueType::Float) {
                            DynamicType::Value(ValueType::Float)
                        } else { left_info.value_type },
                        protection,
                    })
                } else {
                    Err(CheckError::InvalidOperation(format!(
                        "power requires Int/Float base and exponent, got {left_info} and {right_info}"
                    )))
                }
            }
            BinaryOperator::Add
            | BinaryOperator::Sub
            | BinaryOperator::Mul
            | BinaryOperator::Div
            | BinaryOperator::Rem => {
                if left_info.value_type == right_info.value_type
                    && matches!(
                        left_info.value_type,
                        DynamicType::Value(ValueType::Int | ValueType::Float)
                    )
                {
                    Ok(ExpressionInfo {
                        value_type: left_info.value_type,
                        protection,
                    })
                } else {
                    Err(CheckError::InvalidOperation(format!(
                        "arithmetic requires matching Int or Float values, got {left_info} and {right_info}"
                    )))
                }
            }
            BinaryOperator::Equal | BinaryOperator::NotEqual => {
                if matches!(left_info.value_type, DynamicType::None)
                    || matches!(right_info.value_type, DynamicType::None)
                    || left_info.value_type == right_info.value_type
                {
                    Ok(ExpressionInfo::value(ValueType::Bool, protection))
                } else {
                    Err(CheckError::InvalidOperation(format!(
                        "comparison requires matching types, got {left_info} and {right_info}"
                    )))
                }
            }
            BinaryOperator::Greater
            | BinaryOperator::GreaterEqual
            | BinaryOperator::Less
            | BinaryOperator::LessEqual => {
                if left_info.value_type == right_info.value_type
                    && matches!(
                        left_info.value_type,
                        DynamicType::Value(ValueType::Int | ValueType::Float)
                    )
                {
                    Ok(ExpressionInfo::value(ValueType::Bool, protection))
                } else {
                    Err(CheckError::InvalidOperation(format!(
                        "ordered comparison requires matching Int or Float values, got {left_info} and {right_info}"
                    )))
                }
            }
            BinaryOperator::And | BinaryOperator::Or => {
                if left_info.value_type == DynamicType::Value(ValueType::Bool)
                    && right_info.value_type == DynamicType::Value(ValueType::Bool)
                {
                    Ok(ExpressionInfo::value(ValueType::Bool, protection))
                } else {
                    Err(CheckError::InvalidOperation(format!(
                        "logical operation requires Bool values, got {left_info} and {right_info}"
                    )))
                }
            }
        }
    }

    fn ensure_assignable(
        &self,
        name: &str,
        actual: ExpressionInfo,
        expected_type: ValueType,
        target_protection: ProtectionLevel,
    ) -> Result<(), CheckError> {
        if actual.protection > target_protection {
            return Err(CheckError::ProtectionDowngrade {
                name: name.to_owned(),
                source: actual.protection,
                target: target_protection,
            });
        }
        if !actual.is_assignable_to(expected_type, target_protection) {
            return Err(CheckError::TypeMismatch {
                name: name.to_owned(),
                expected: expected_type,
                actual: actual.reported_type(),
            });
        }
        Ok(())
    }

    fn with_scope<T>(
        &mut self,
        body: impl FnOnce(&mut Self) -> Result<T, CheckError>,
    ) -> Result<T, CheckError> {
        self.vtime_scopes.push(HashMap::new());
        self.vtime_alias_scopes.push(HashMap::new());
        let result = body(self);
        self.vtime_scopes.pop();
        self.vtime_alias_scopes.pop();
        result
    }

    fn visible_projection_state(&self, name: &str) -> VisibleProjectionState {
        self.visible_projection_states
            .get(name)
            .copied()
            .unwrap_or(VisibleProjectionState::Clear)
    }

    fn merge_visible_projection_states(
        &mut self,
        states: &[HashMap<String, VisibleProjectionState>],
    ) {
        let names = states
            .iter()
            .flat_map(|state| state.keys().cloned())
            .collect::<HashSet<_>>();
        let mut merged = HashMap::new();
        for name in names {
            let first = states
                .first()
                .and_then(|state| state.get(&name).copied())
                .unwrap_or(VisibleProjectionState::Clear);
            let same = states.iter().all(|state| {
                state
                    .get(&name)
                    .copied()
                    .unwrap_or(VisibleProjectionState::Clear)
                    == first
            });
            merged.insert(
                name,
                if same {
                    first
                } else {
                    VisibleProjectionState::Unknown
                },
            );
        }
        self.visible_projection_states = merged;
    }

    fn declare_vtime(&mut self, name: String, protection: ProtectionLevel) {
        self.declare_vtime_with_alias(name, protection, None);
    }

    fn declare_vtime_with_alias(
        &mut self,
        name: String,
        protection: ProtectionLevel,
        list_alias: Option<String>,
    ) {
        if self.vtime_scopes.is_empty() {
            self.vtime_scopes.push(HashMap::new());
            self.vtime_alias_scopes.push(HashMap::new());
        }
        self.vtime_scopes
            .last_mut()
            .unwrap()
            .insert(name.clone(), protection);
        self.vtime_alias_scopes
            .last_mut()
            .unwrap()
            .insert(name, list_alias);
    }

    fn update_vtime(&mut self, name: &str, protection: ProtectionLevel) {
        for scope in self.vtime_scopes.iter_mut().rev() {
            if let Some(value) = scope.get_mut(name) {
                *value = protection;
                return;
            }
        }
    }

    fn update_vtime_alias(&mut self, name: &str, list_alias: Option<String>) {
        for scope in self.vtime_alias_scopes.iter_mut().rev() {
            if let Some(value) = scope.get_mut(name) {
                *value = list_alias;
                return;
            }
        }
    }

    fn vtime_list_alias(&self, name: &str) -> Option<String> {
        self.vtime_alias_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
            .flatten()
    }

    fn expression_list_alias(&self, expression: &Expression) -> Option<String> {
        match expression {
            Expression::Variable(name) => match self.symbols.get(name) {
                Some(Symbol::List { .. }) => Some(name.clone()),
                _ => self.vtime_list_alias(name),
            },
            Expression::Grouped(inner) | Expression::Unpack(inner) => self.expression_list_alias(inner),
            _ => None,
        }
    }

    fn raise_list_alias_protection(&mut self, list_name: &str, protection: ProtectionLevel) {
        if let Some(Symbol::List {
            protection: current,
        }) = self.symbols.get_mut(list_name)
        {
            *current = (*current).max(protection);
        }

        let aliases = self
            .vtime_alias_scopes
            .iter()
            .flat_map(|scope| scope.iter())
            .filter_map(|(name, alias)| {
                (alias.as_deref() == Some(list_name)).then_some(name.clone())
            })
            .collect::<Vec<_>>();
        for alias in aliases {
            let current = self.vtime_protection(&alias).unwrap_or(ProtectionLevel::Av);
            self.update_vtime(&alias, current.max(protection));
        }
    }

    fn vtime_protection(&self, name: &str) -> Option<ProtectionLevel> {
        self.vtime_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn is_vtime(&self, name: &str) -> bool {
        self.vtime_protection(name).is_some()
    }

    fn name_exists(&self, name: &str) -> bool {
        self.symbols.contains_key(name) || self.is_vtime(name)
    }
}

fn conversion_type(name: &str) -> Option<ValueType> {
    match name {
        "int" => Some(ValueType::Int),
        "float" => Some(ValueType::Float),
        "bool" => Some(ValueType::Bool),
        "str" => Some(ValueType::Str),
        "bytes" => Some(ValueType::Bytes),
        "json" => Some(ValueType::Json),
        _ => None,
    }
}

fn expression_variable_name(expression: &Expression) -> Option<&str> {
    match expression {
        Expression::Variable(name) => Some(name),
        Expression::Grouped(inner) | Expression::Unpack(inner) => expression_variable_name(inner),
        _ => None,
    }
}

fn secret_visible_expression_is_pure(expression: &Expression) -> bool {
    match expression {
        Expression::Literal(_)
        | Expression::None
        | Expression::Variable(_)
        | Expression::SelfCheck(_) => true,
        Expression::Input | Expression::NamedInput(_) | Expression::SecretInput => false,
        Expression::Call { .. } => false,
        Expression::Unpack(inner) | Expression::Grouped(inner) => {
            secret_visible_expression_is_pure(inner)
        }
        Expression::ListLiteral(elements) => elements
            .iter()
            .all(|element| secret_visible_expression_is_pure(&element.value)),
        Expression::Index { target, index } => {
            secret_visible_expression_is_pure(target)
                && secret_visible_expression_is_pure(index)
        }
        Expression::Slice {
            target,
            start,
            end,
            step,
        } => {
            secret_visible_expression_is_pure(target)
                && start
                    .as_deref()
                    .is_none_or(secret_visible_expression_is_pure)
                && end
                    .as_deref()
                    .is_none_or(secret_visible_expression_is_pure)
                && step
                    .as_deref()
                    .is_none_or(secret_visible_expression_is_pure)
        }
        Expression::Unary { expression, .. } => secret_visible_expression_is_pure(expression),
        Expression::Binary { left, right, .. } => {
            secret_visible_expression_is_pure(left)
                && secret_visible_expression_is_pure(right)
        }
    }
}

pub fn validate_variable_name(name: &str) -> Result<(), CheckError> {
    if name.is_empty()
        || is_reserved_word(name)
        || name.starts_with('.')
        || name.ends_with('.')
        || name.contains("..")
    {
        return Err(CheckError::InvalidName(name.to_owned()));
    }

    for part in name.split('.') {
        let mut chars = part.chars();
        let Some(first) = chars.next() else {
            return Err(CheckError::InvalidName(name.to_owned()));
        };
        if !is_ident_start(first) || !chars.all(is_ident_continue) {
            return Err(CheckError::InvalidName(name.to_owned()));
        }
    }

    Ok(())
}

fn validate_composition_name(name: &str) -> Result<(), CheckError> {
    if name.is_empty() || name.starts_with('.') || name.ends_with('.') || name.contains("..") {
        return Err(CheckError::InvalidName(name.to_owned()));
    }

    for part in name.split('.') {
        let mut chars = part.chars();
        let Some(first) = chars.next() else {
            return Err(CheckError::InvalidName(name.to_owned()));
        };
        if !is_ident_start(first) || !chars.all(is_ident_continue) {
            return Err(CheckError::InvalidName(name.to_owned()));
        }
    }

    Ok(())
}

const STANDARD_EXPORTS: &[&str] = &[
    "__decorator_begin", "__decorator_step", "__decorator_done", "__decorator_result", "__decorator_end",
    "keypl", "reserve", "lock", "unlock", "lockIt", "unlockIt", "dict_new", "dict_index_named",
    "del",
    "pick",
    "add",
    "set",
    "get",
    "pop",
    "int",
    "float",
    "bool",
    "str",
    "bytes",
    "json",
    "encode",
    "split",
    "join",
    "len",
    "typeof",
    "contains",
    "ord",
    "char",
    "pow",
    "timer_start",
    "timer_stop",
    "timer_elapsed",
    "now_utc",
    "sys_cwd",
    "sys_env",
    "sys_os",
    "sys_arch",
    "sys_cpu_count",
    "sys_path_separator",
    "sys_pid",
    "sys_hostname",
    "sys_executable",
    "sys_temp_dir",
    "data_getline", "data_count",
    "fs_read",
    "fs_read_bytes",
    "fs_write",
    "fs_append",
    "fs_write_bytes",
    "fs_exists",
    "fs_canonicalize",
    "fs_remove",
    "fs_mkdir",
    "fs_copy",
    "fs_list",
    "fs_is_dir",
    "fs_size",
    "fs_rename",
    "fs_remove_all",
    "process_run",
    "net_connect",
    "net_tls_connect",
    "net_listen",
    "net_udp_bind",
    "net_accept",
    "net_send",
    "net_receive",
    "net_udp_send_to",
    "net_udp_receive_from",
    "net_close",
    "net_set_timeout",
    "sha1",
    "sha256",
    "sha512",
    "sha3_384",
    "windows_available",
    "windows_load_library",
    "windows_get_procedure",
    "windows_create_callback",
    "windows_next_callback",
    "windows_destroy_callback",
    "windows_call",
    "windows_close_library",
    "windows_retire_handle",
    "windows_adopt_handle",
    "windows_last_error",
    "windows_utf16",
    "windows_message_box",
    "windows_create_window",
    "windows_create_window_configured",
    "windows_show_window",
    "windows_destroy_window",
    "windows_run_message_loop",
    "windows_pump_messages",
    "windows_next_event",
    "windows_create_control",
    "windows_set_window_text",
    "windows_window_text",
    "windows_move_window",
    "windows_selection",
    "windows_set_selection",
    "windows_replace_selection",
    "windows_line_count",
    "windows_set_text_color",
    "windows_set_background_color",
    "windows_set_text_bold",
    "windows_set_text_font",
    "windows_run_process",
    "windows_open_file_dialog",
    "windows_save_file_dialog",
    "windows_create_menu",
    "windows_append_menu_item",
    "windows_append_submenu",
    "windows_append_menu_separator",
    "windows_set_menu",
    "windows_set_menu_item_enabled",
    "windows_set_menu_item_checked",
    "windows_destroy_menu",
    "windows_wait_event",
    "windows_load_icon",
    "windows_set_window_icon",
    "windows_destroy_icon",
    "windows_set_deferred_close",
    "windows_set_timer",
    "windows_kill_timer",
    "windows_enable_window",
    "windows_invalidate_window",
    "windows_client_size",
    "windows_set_minimum_size",
    "windows_create_accelerators",
    "windows_set_accelerators",
    "windows_destroy_accelerators",
    "windows_can_undo",
    "windows_undo",
    "windows_can_redo",
    "windows_redo",
    "windows_clear_history",
    "windows_event_mask",
    "windows_set_event_mask",
    "windows_first_visible_line",
    "windows_scroll_lines",
    "windows_focus",
    "windows_find_text",
    "windows_start_process",
    "windows_start_interactive_process",
    "windows_write_process_stdin",
    "windows_close_process_stdin",
    "windows_poll_process",
    "windows_wait_process",
    "windows_terminate_process",
    "windows_load_resource_icon",
    "raw_realloc",
];

fn is_base_export(name: &str) -> bool {
    STANDARD_EXPORTS.contains(&name)
}

fn namespace_symbol<'a>(function: &'a str, namespace: &str) -> Option<&'a str> {
    function
        .strip_prefix(namespace)
        .and_then(|rest| rest.strip_prefix('.').or_else(|| rest.strip_prefix("::")))
        .filter(|symbol| !symbol.contains('.') && !symbol.contains("::"))
}

fn integer_literal_value(expression: &Expression) -> Option<i64> {
    match expression {
        Expression::Literal(Value::Int(value)) => Some(*value),
        Expression::Unary {
            operator: UnaryOperator::Negate,
            expression,
        } => integer_literal_value(expression)?.checked_neg(),
        Expression::Grouped(expression) | Expression::Unpack(expression) => integer_literal_value(expression),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum StaticNumber {
    Int(i64),
    Float(f64),
}

fn static_number(expression: &Expression) -> Option<StaticNumber> {
    match expression {
        Expression::Literal(Value::Int(value)) => Some(StaticNumber::Int(*value)),
        Expression::Literal(Value::Float(value)) => Some(StaticNumber::Float(*value)),
        Expression::Unary {
            operator: UnaryOperator::Negate,
            expression,
        } => match static_number(expression)? {
            StaticNumber::Int(value) => value.checked_neg().map(StaticNumber::Int),
            StaticNumber::Float(value) => Some(StaticNumber::Float(-value)),
        },
        Expression::Grouped(expression) | Expression::Unpack(expression) => static_number(expression),
        _ => None,
    }
}

fn static_number_in_range(value: StaticNumber, start: StaticNumber, end: StaticNumber) -> bool {
    match (value, start, end) {
        (StaticNumber::Int(value), StaticNumber::Int(start), StaticNumber::Int(end)) => {
            start <= value && value <= end
        }
        (StaticNumber::Float(value), StaticNumber::Float(start), StaticNumber::Float(end)) => {
            start <= value && value <= end
        }
        _ => false,
    }
}

fn static_ranges_overlap(
    left_start: StaticNumber,
    left_end: StaticNumber,
    right_start: StaticNumber,
    right_end: StaticNumber,
) -> bool {
    match (left_start, left_end, right_start, right_end) {
        (
            StaticNumber::Int(left_start),
            StaticNumber::Int(left_end),
            StaticNumber::Int(right_start),
            StaticNumber::Int(right_end),
        ) => left_start <= right_end && right_start <= left_end,
        (
            StaticNumber::Float(left_start),
            StaticNumber::Float(left_end),
            StaticNumber::Float(right_start),
            StaticNumber::Float(right_end),
        ) => left_start <= right_end && right_start <= left_end,
        _ => false,
    }
}

fn static_range_is_empty(start: &Expression, end: &Expression) -> bool {
    match (static_number(start), static_number(end)) {
        (Some(StaticNumber::Int(start)), Some(StaticNumber::Int(end))) => start > end,
        (Some(StaticNumber::Float(start)), Some(StaticNumber::Float(end))) => start > end,
        _ => false,
    }
}

fn match_patterns_overlap(left: &MatchPattern, right: &MatchPattern) -> bool {
    if left == right {
        return true;
    }

    match (left, right) {
        (MatchPattern::Value(left), MatchPattern::Value(right)) => left == right,
        (MatchPattern::Value(value), MatchPattern::InclusiveRange { start, end })
        | (MatchPattern::InclusiveRange { start, end }, MatchPattern::Value(value)) => match (
            static_number(value),
            static_number(start),
            static_number(end),
        ) {
            (Some(value), Some(start), Some(end)) => static_number_in_range(value, start, end),
            _ => false,
        },
        (
            MatchPattern::InclusiveRange {
                start: left_start,
                end: left_end,
            },
            MatchPattern::InclusiveRange {
                start: right_start,
                end: right_end,
            },
        ) => match (
            static_number(left_start),
            static_number(left_end),
            static_number(right_start),
            static_number(right_end),
        ) {
            (Some(left_start), Some(left_end), Some(right_start), Some(right_end)) => {
                static_ranges_overlap(left_start, left_end, right_start, right_end)
            }
            _ => false,
        },
    }
}

fn block_definitely_returns(statements: &[Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        Statement::Return(_) | Statement::ErrorReturn { .. } => true,
        Statement::If(if_statement) => {
            block_definitely_returns(&if_statement.body)
                && if_statement
                    .else_if_branches
                    .iter()
                    .all(|branch| block_definitely_returns(&branch.body))
                && if_statement
                    .else_body
                    .as_deref()
                    .is_some_and(block_definitely_returns)
        }
        Statement::Match(match_statement) => {
            !match_statement.cases.is_empty()
                && match_statement
                    .cases
                    .iter()
                    .all(|case| block_definitely_returns(&case.body))
                && match_statement
                    .default_body
                    .as_deref()
                    .is_some_and(block_definitely_returns)
        }
        _ => false,
    })
}

fn validate_standard_call_prefixes(
    statements: &[Statement],
    std_open: bool,
) -> Result<(), CheckError> {
    for statement in statements {
        match statement {
            Statement::VariableDecl(decl) => {
                validate_expression_prefixes(&decl.initial_value, std_open)?
            }
            Statement::InferredDecl { initial_value, .. } => {
                validate_expression_prefixes(initial_value, std_open)?
            }
            Statement::ListDecl(decl) => {
                for element in &decl.elements {
                    validate_expression_prefixes(&element.value, std_open)?;
                }
            }
            Statement::DictDecl(decl) => {
                for entry in &decl.entries {
                    validate_expression_prefixes(&entry.value, std_open)?;
                    for value in &entry.reserves {
                        validate_expression_prefixes(value, std_open)?;
                    }
                }
            }
            Statement::VTimeDecl(decl) => {
                validate_expression_prefixes(&decl.initial_value, std_open)?
            }
            Statement::FunctionDecl(function) => {
                validate_standard_call_prefixes(&function.body, std_open)?
            }
            Statement::DecoratorDecl { body, .. } => {
                validate_standard_call_prefixes(body, std_open)?
            }
            Statement::Decorated { target, .. } => {
                validate_standard_call_prefixes(std::slice::from_ref(target.as_ref()), std_open)?
            }
            Statement::StationDecl(station) => {
                for field in &station.fields {
                    validate_standard_call_prefixes(std::slice::from_ref(field.declaration.as_ref()), std_open)?;
                }
            }
            Statement::ThreadDecl(thread) => {
                validate_standard_call_prefixes(&thread.fields, std_open)?;
                validate_standard_call_prefixes(&thread.body, std_open)?;
            }
            Statement::SecretVisibleBlock { source, body } => {
                validate_expression_prefixes(source, std_open)?;
                validate_standard_call_prefixes(body, std_open)?;
            }
            Statement::SecretVisibleIntBlock { source, min, max, body } => {
                validate_expression_prefixes(source, std_open)?;
                validate_expression_prefixes(min, std_open)?;
                validate_expression_prefixes(max, std_open)?;
                validate_standard_call_prefixes(body, std_open)?;
            }
            Statement::Go { guard, .. } => {
                if let Some(guard) = guard {
                    validate_expression_prefixes(guard, std_open)?;
                }
            }
            Statement::Assignment(assignment) => {
                validate_expression_prefixes(&assignment.value, std_open)?
            }
            Statement::AddToList { element, .. } => {
                validate_expression_prefixes(&element.value, std_open)?
            }
            Statement::SetListElement { index, element, .. } => {
                validate_expression_prefixes(index, std_open)?;
                validate_expression_prefixes(&element.value, std_open)?;
            }
            Statement::SetDictElement { key, value, .. } => {
                validate_expression_prefixes(key, std_open)?;
                validate_expression_prefixes(value, std_open)?;
            }
            Statement::Expression(expression)
            | Statement::Out(expression)
            | Statement::Fail(expression)
            | Statement::Return(expression) => validate_expression_prefixes(expression, std_open)?,
            Statement::ErrorReturn { message, code } => {
                validate_expression_prefixes(message, std_open)?;
                validate_expression_prefixes(code, std_open)?;
            }
            Statement::Stop(Some(expression)) => {
                validate_expression_prefixes(expression, std_open)?
            }
            Statement::If(if_statement) => {
                validate_expression_prefixes(&if_statement.condition, std_open)?;
                validate_standard_call_prefixes(&if_statement.body, std_open)?;
                for branch in &if_statement.else_if_branches {
                    validate_expression_prefixes(&branch.condition, std_open)?;
                    validate_standard_call_prefixes(&branch.body, std_open)?;
                }
                if let Some(body) = &if_statement.else_body {
                    validate_standard_call_prefixes(body, std_open)?;
                }
            }
            Statement::TimedIf(if_statement) => {
                validate_expression_prefixes(&if_statement.condition, std_open)?;
                validate_standard_call_prefixes(&if_statement.body, std_open)?;
                for branch in &if_statement.else_if_branches {
                    validate_expression_prefixes(&branch.condition, std_open)?;
                    validate_standard_call_prefixes(&branch.body, std_open)?;
                }
                if let Some(body) = &if_statement.else_body {
                    validate_standard_call_prefixes(body, std_open)?;
                }
            }
            Statement::While(while_statement) => {
                validate_expression_prefixes(&while_statement.condition, std_open)?;
                validate_expression_prefixes(&while_statement.limit, std_open)?;
                validate_standard_call_prefixes(&while_statement.body, std_open)?;
                if let Some(body) = &while_statement.limit_body {
                    validate_standard_call_prefixes(body, std_open)?;
                }
                if let Some(body) = &while_statement.else_body {
                    validate_standard_call_prefixes(body, std_open)?;
                }
            }
            Statement::Match(match_statement) => {
                validate_expression_prefixes(&match_statement.value, std_open)?;
                for case in &match_statement.cases {
                    for pattern in &case.patterns {
                        match pattern {
                            MatchPattern::Value(value) => {
                                validate_expression_prefixes(value, std_open)?
                            }
                            MatchPattern::InclusiveRange { start, end } => {
                                validate_expression_prefixes(start, std_open)?;
                                validate_expression_prefixes(end, std_open)?;
                            }
                        }
                    }
                    validate_standard_call_prefixes(&case.body, std_open)?;
                }
                if let Some(body) = &match_statement.default_body {
                    validate_standard_call_prefixes(body, std_open)?;
                }
            }
            Statement::Pick(pick_statement) => {
                validate_expression_prefixes(&pick_statement.value, std_open)?;
                validate_standard_call_prefixes(&pick_statement.body, std_open)?;
            }
            Statement::Include(_)
            | Statement::Exclude { .. }
            | Statement::UsingNamespace(_)
            | Statement::NoConflicts(_)
            | Statement::InfoAssignment(_)
            | Statement::SecretUp(_)
            | Statement::Stop(None)
            | Statement::Break
            | Statement::Continue => {}
        }
    }
    Ok(())
}

fn validate_expression_prefixes(expression: &Expression, std_open: bool) -> Result<(), CheckError> {
    match expression {
        Expression::Call { name, args, .. } => {
            if is_base_export(name) && !std_open {
                return Err(CheckError::StandardPrefixRequired(name.clone()));
            }
            for arg in args {
                validate_expression_prefixes(arg, std_open)?;
            }
        }
        Expression::ListLiteral(elements) => {
            for element in elements {
                validate_expression_prefixes(&element.value, std_open)?;
            }
        }
        Expression::Index { target, index } => {
            validate_expression_prefixes(target, std_open)?;
            validate_expression_prefixes(index, std_open)?;
        }
        Expression::Slice {
            target,
            start,
            end,
            step,
        } => {
            validate_expression_prefixes(target, std_open)?;
            for bound in [start, end, step].into_iter().flatten() {
                validate_expression_prefixes(bound, std_open)?;
            }
        }
        Expression::Grouped(inner) | Expression::Unpack(inner)
        | Expression::Unary {
            expression: inner, ..
        } => {
            validate_expression_prefixes(inner, std_open)?;
        }
        Expression::Binary { left, right, .. } => {
            validate_expression_prefixes(left, std_open)?;
            validate_expression_prefixes(right, std_open)?;
        }
        Expression::Literal(_)
        | Expression::None
        | Expression::Input
        | Expression::NamedInput(_)
        | Expression::SecretInput
        | Expression::Variable(_)
        | Expression::SelfCheck(_) => {}
    }
    Ok(())
}

/// Validate the source-only part of named call arguments before a linked
/// program is handed to the self-hosted checker.  The bootstrap IR erases
/// `name=` labels deliberately, so letting malformed labels through here would
/// turn a readability annotation into silent argument reordering.
fn validate_named_call_labels(statements: &[Statement]) -> Result<(), CheckError> {
    let mut functions = HashMap::<&str, &[String]>::new();
    collect_named_call_functions(statements, &mut functions);
    for statement in statements {
        validate_named_call_statement(statement, &functions)?;
    }
    Ok(())
}

fn collect_named_call_functions<'a>(
    statements: &'a [Statement],
    functions: &mut HashMap<&'a str, &'a [String]>,
) {
    for statement in statements {
        match statement {
            Statement::FunctionDecl(function) => {
                functions.insert(function.name.as_str(), function.params.as_slice());
                collect_named_call_functions(&function.body, functions);
            }
            Statement::If(branches) | Statement::TimedIf(branches) => {
                collect_named_call_functions(&branches.body, functions);
                for branch in &branches.else_if_branches {
                    collect_named_call_functions(&branch.body, functions);
                }
                if let Some(body) = &branches.else_body {
                    collect_named_call_functions(body, functions);
                }
            }
            Statement::While(loop_body) => {
                collect_named_call_functions(&loop_body.body, functions);
                if let Some(body) = &loop_body.limit_body {
                    collect_named_call_functions(body, functions);
                }
                if let Some(body) = &loop_body.else_body {
                    collect_named_call_functions(body, functions);
                }
            }
            Statement::Match(match_statement) => {
                for case in &match_statement.cases {
                    collect_named_call_functions(&case.body, functions);
                }
                if let Some(body) = &match_statement.default_body {
                    collect_named_call_functions(body, functions);
                }
            }
            Statement::Pick(pick_statement) => {
                collect_named_call_functions(&pick_statement.body, functions);
            }
            Statement::StationDecl(station) => {
                for field in &station.fields {
                    collect_named_call_functions(std::slice::from_ref(field.declaration.as_ref()), functions);
                }
            }
            Statement::ThreadDecl(thread) => {
                collect_named_call_functions(&thread.fields, functions);
                collect_named_call_functions(&thread.body, functions);
            }
            Statement::SecretVisibleBlock { body, .. } | Statement::SecretVisibleIntBlock { body, .. } => {
                collect_named_call_functions(body, functions);
            }
            _ => {}
        }
    }
}

fn validate_named_call_statement(
    statement: &Statement,
    functions: &HashMap<&str, &[String]>,
) -> Result<(), CheckError> {
    let mut validate = |expression: &Expression| validate_named_call_expression(expression, functions);
    match statement {
        Statement::VariableDecl(decl) => validate(&decl.initial_value),
        Statement::InferredDecl { initial_value, .. } => validate(initial_value),
        Statement::ListDecl(decl) => decl.elements.iter().try_for_each(|element| validate(&element.value)),
        Statement::DictDecl(decl) => decl.entries.iter().try_for_each(|entry| {
            validate(&entry.value)?;
            entry.reserves.iter().try_for_each(&mut validate)
        }),
        Statement::SetDictElement { key, value, .. } => {
            validate(key)?;
            validate(value)
        }
        Statement::VTimeDecl(decl) => validate(&decl.initial_value),
        Statement::FunctionDecl(function) => function.body.iter().try_for_each(|item| validate_named_call_statement(item, functions)),
        Statement::DecoratorDecl { body, .. } => body.iter().try_for_each(|item| validate_named_call_statement(item, functions)),
        Statement::Decorated { target, .. } => validate_named_call_statement(target, functions),
        Statement::StationDecl(station) => station.fields.iter().try_for_each(|field| {
            validate_named_call_statement(field.declaration.as_ref(), functions)
        }),
        Statement::ThreadDecl(thread) => {
            thread.fields.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            thread.body.iter().try_for_each(|item| validate_named_call_statement(item, functions))
        }
        Statement::SecretVisibleBlock { source, body } => {
            validate(source)?;
            body.iter().try_for_each(|item| validate_named_call_statement(item, functions))
        }
        Statement::SecretVisibleIntBlock { source, min, max, body } => {
            validate(source)?;
            validate(min)?;
            validate(max)?;
            body.iter().try_for_each(|item| validate_named_call_statement(item, functions))
        }
        Statement::TimedIf(branches) | Statement::If(branches) => {
            validate(&branches.condition)?;
            branches.body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            for branch in &branches.else_if_branches {
                validate(&branch.condition)?;
                branch.body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            }
            if let Some(body) = &branches.else_body {
                body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            }
            Ok(())
        }
        Statement::Go { guard, .. } => guard.as_ref().map_or(Ok(()), |guard| validate(guard)),
        Statement::Assignment(assignment) => validate(&assignment.value),
        Statement::AddToList { element, .. } => validate(&element.value),
        Statement::SetListElement { index, element, .. } => {
            validate(index)?;
            validate(&element.value)
        }
        Statement::Expression(expression)
        | Statement::Out(expression)
        | Statement::Fail(expression)
        | Statement::Return(expression) => validate(expression),
        Statement::ErrorReturn { message, code } => {
            validate(message)?;
            validate(code)
        }
        Statement::Stop(Some(expression)) => validate(expression),
        Statement::Stop(None)
        | Statement::Include(_)
        | Statement::Exclude { .. }
        | Statement::UsingNamespace(_)
        | Statement::NoConflicts(_)
        | Statement::InfoAssignment(_)
        | Statement::SecretUp(_)
        | Statement::Break
        | Statement::Continue => Ok(()),
        Statement::While(loop_body) => {
            validate(&loop_body.condition)?;
            validate(&loop_body.limit)?;
            loop_body.body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            if let Some(body) = &loop_body.limit_body {
                body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            }
            if let Some(body) = &loop_body.else_body {
                body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            }
            Ok(())
        }
        Statement::Match(match_statement) => {
            validate(&match_statement.value)?;
            for case in &match_statement.cases {
                for pattern in &case.patterns {
                    match pattern {
                        MatchPattern::Value(value) => validate(value)?,
                        MatchPattern::InclusiveRange { start, end } => {
                            validate(start)?;
                            validate(end)?;
                        }
                    }
                }
                case.body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            }
            if let Some(body) = &match_statement.default_body {
                body.iter().try_for_each(|item| validate_named_call_statement(item, functions))?;
            }
            Ok(())
        }
        Statement::Pick(pick_statement) => {
            validate(&pick_statement.value)?;
            pick_statement.body.iter().try_for_each(|item| validate_named_call_statement(item, functions))
        }
    }
}

fn validate_named_call_expression(
    expression: &Expression,
    functions: &HashMap<&str, &[String]>,
) -> Result<(), CheckError> {
    match expression {
        Expression::Call { name, args, arg_names } => {
            if arg_names.len() != args.len() {
                return Err(CheckError::InvalidOperation(format!(
                    "call `{name}` has malformed named-argument metadata"
                )));
            }
            if arg_names.iter().any(Option::is_some) {
                let Some(parameters) = functions.get(name.as_str()) else {
                    return Err(CheckError::InvalidOperation(format!(
                        "{name} does not expose named parameters"
                    )));
                };
                for (index, label) in arg_names
                    .iter()
                    .enumerate()
                    .filter_map(|(index, label)| label.as_ref().map(|label| (index, label)))
                {
                    let Some(expected) = parameters.get(index) else {
                        return Err(CheckError::InvalidOperation(format!(
                            "named argument `{label}` is out of range for `{name}`"
                        )));
                    };
                    if label != expected {
                        return Err(CheckError::InvalidOperation(format!(
                            "named argument `{label}` is out of order; parameter {} is `{expected}`",
                            index + 1
                        )));
                    }
                }
            }
            args.iter().try_for_each(|arg| validate_named_call_expression(arg, functions))
        }
        Expression::ListLiteral(elements) => elements
            .iter()
            .try_for_each(|element| validate_named_call_expression(&element.value, functions)),
        Expression::Index { target, index } => {
            validate_named_call_expression(target, functions)?;
            validate_named_call_expression(index, functions)
        }
        Expression::Slice { target, start, end, step } => {
            validate_named_call_expression(target, functions)?;
            for bound in [start, end, step].into_iter().flatten() {
                validate_named_call_expression(bound, functions)?;
            }
            Ok(())
        }
        Expression::Grouped(inner) | Expression::Unpack(inner) | Expression::Unary { expression: inner, .. } => {
            validate_named_call_expression(inner, functions)
        }
        Expression::Binary { left, right, .. } => {
            validate_named_call_expression(left, functions)?;
            validate_named_call_expression(right, functions)
        }
        Expression::Literal(_)
        | Expression::None
        | Expression::Input
        | Expression::NamedInput(_)
        | Expression::SecretInput
        | Expression::Variable(_)
        | Expression::SelfCheck(_) => Ok(()),
    }
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphanumeric()
}

fn is_reserved_word(name: &str) -> bool {
    matches!(
        name,
        "if" | "else"
            | "while"
            | "pick"
            | "break"
            | "continue"
            | "func"
            | "return"
            | "true"
            | "false"
            | "and"
            | "or"
            | "not"
            | "out"
            | "input"
            | "secret"
            | "secretup"
            | "info"
            | "stop"
            | "fail"
            | "include"
            | "exclude"
            | "NONE"
            | "VTime"
            | "List"
            | "AV"
            | "ASV"
            | "SASV"
            | "add"
            | "set"
            | "get"
            | "pop"
            | "del"
            | "int"
            | "float"
            | "bool"
            | "str"
            | "bytes"
            | "json"
            | "encode"
            | "split"
            | "len"
            | "typeof"
            | "contains"
            | "join"
            | "ord"
            | "char"
            | "pow"
            | "AVInt"
            | "AVFloat"
            | "AVBool"
            | "AVStr"
            | "AVBytes"
            | "AVJson"
            | "ASVInt"
            | "ASVFloat"
            | "ASVBool"
            | "ASVStr"
            | "ASVBytes"
            | "ASVJson"
            | "SASVInt"
            | "SASVFloat"
            | "SASVBool"
            | "SASVStr"
            | "SASVBytes"
            | "SASVJson"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(name: &str, kind: VariableKind, value_type: ValueType, value: Expression) -> Statement {
        Statement::VariableDecl(VariableDecl {
            kind,
            value_type,
            name: name.to_owned(),
            initial_value: value,
        })
    }

    fn av_decl(name: &str, value_type: ValueType, value: Expression) -> Statement {
        decl(name, VariableKind::Av, value_type, value)
    }

    #[test]
    fn rejects_duplicate_names_even_with_different_kinds() {
        let program = Program::new(vec![
            av_decl("x", ValueType::Int, Expression::Literal(Value::Int(4))),
            decl(
                "x",
                VariableKind::Asv,
                ValueType::Str,
                Expression::Literal(Value::Str("secret".to_owned())),
            ),
        ]);
        assert_eq!(
            validate_program(&program),
            Err(CheckError::DuplicateVariable("x".to_owned()))
        );
    }

    #[test]
    fn rejects_string_concatenation_with_plus() {
        let program = Program::new(vec![av_decl(
            "x",
            ValueType::Str,
            Expression::Binary {
                left: Box::new(Expression::Literal(Value::Str("a".to_owned()))),
                operator: BinaryOperator::Add,
                right: Box::new(Expression::Literal(Value::Str("b".to_owned()))),
            },
        )]);
        assert!(matches!(
            validate_program(&program),
            Err(CheckError::InvalidOperation(_))
        ));
    }

    #[test]
    fn allows_integer_division_to_stay_integer() {
        let program = Program::new(vec![av_decl(
            "x",
            ValueType::Int,
            Expression::Binary {
                left: Box::new(Expression::Literal(Value::Int(5))),
                operator: BinaryOperator::Div,
                right: Box::new(Expression::Literal(Value::Int(2))),
            },
        )]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn power_accepts_float_exponents_and_preserves_protection() {
        let valid = Program::new(vec![
            decl(
                "base",
                VariableKind::Asv,
                ValueType::Float,
                Expression::Literal(Value::Float(2.0)),
            ),
            decl(
                "result",
                VariableKind::Asv,
                ValueType::Float,
                Expression::Binary {
                    left: Box::new(Expression::Variable("base".to_owned())),
                    operator: BinaryOperator::Pow,
                    right: Box::new(Expression::Literal(Value::Int(3))),
                },
            ),
        ]);
        assert_eq!(validate_program(&valid), Ok(()));

        let float_exponent = Program::new(vec![decl(
            "result",
            VariableKind::Av,
            ValueType::Float,
            Expression::Binary {
                left: Box::new(Expression::Literal(Value::Int(2))),
                operator: BinaryOperator::Pow,
                right: Box::new(Expression::Literal(Value::Float(3.0))),
            },
        )]);
        assert_eq!(validate_program(&float_exponent), Ok(()));
    }

    #[test]
    fn allows_none_for_any_declared_type() {
        let program = Program::new(vec![
            av_decl("x", ValueType::Int, Expression::None),
            av_decl("s", ValueType::Str, Expression::None),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn rejects_secret_input_for_av() {
        let program = Program::new(vec![av_decl(
            "token",
            ValueType::Str,
            Expression::SecretInput,
        )]);
        assert_eq!(
            validate_program(&program),
            Err(CheckError::SecretExpressionDenied("token".to_owned()))
        );
    }

    #[test]
    fn allows_info_about_sasv() {
        let program = Program::new(vec![
            av_decl(
                "value_type",
                ValueType::Str,
                Expression::Literal(Value::Str(String::new())),
            ),
            av_decl(
                "protection",
                ValueType::Str,
                Expression::Literal(Value::Str(String::new())),
            ),
            decl(
                "master_key",
                VariableKind::Sasv,
                ValueType::Str,
                Expression::Literal(Value::Str("raw".to_owned())),
            ),
            Statement::InfoAssignment(InfoAssignment {
                type_target: "value_type".to_owned(),
                protection_target: "protection".to_owned(),
                source: "master_key".to_owned(),
            }),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn rejects_info_about_vtime() {
        let program = Program::new(vec![
            av_decl(
                "value_type",
                ValueType::Str,
                Expression::Literal(Value::Str(String::new())),
            ),
            av_decl(
                "protection",
                ValueType::Str,
                Expression::Literal(Value::Str(String::new())),
            ),
            Statement::VTimeDecl(VTimeDecl {
                name: "tmp".to_owned(),
                initial_value: Expression::Literal(Value::Int(1)),
            }),
            Statement::InfoAssignment(InfoAssignment {
                type_target: "value_type".to_owned(),
                protection_target: "protection".to_owned(),
                source: "tmp".to_owned(),
            }),
        ]);
        assert_eq!(
            validate_program(&program),
            Err(CheckError::UnknownVariable("tmp".to_owned()))
        );
    }

    #[test]
    fn rejects_out_for_secrets() {
        let program = Program::new(vec![
            decl(
                "token",
                VariableKind::Asv,
                ValueType::Str,
                Expression::Literal(Value::Str("raw".to_owned())),
            ),
            Statement::Out(Expression::Variable("token".to_owned())),
        ]);
        assert_eq!(
            validate_program(&program),
            Err(CheckError::SecretExpressionDenied(
                "Variable(\"token\")".to_owned()
            ))
        );
    }

    #[test]
    fn accepts_while_limit_minus_one_as_unlimited() {
        let program = Program::new(vec![
            av_decl("x", ValueType::Int, Expression::Literal(Value::Int(0))),
            Statement::While(WhileStatement {
                condition: Expression::Binary {
                    left: Box::new(Expression::Variable("x".to_owned())),
                    operator: BinaryOperator::Less,
                    right: Box::new(Expression::Literal(Value::Int(10))),
                },
                limit: Expression::Literal(Value::Int(-1)),
                body: vec![Statement::Break],
                limit_body: None,
                else_body: None,
            }),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn rejects_loop_limits_below_minus_one() {
        let program = Program::new(vec![
            av_decl("x", ValueType::Int, Expression::Literal(Value::Int(0))),
            Statement::While(WhileStatement {
                condition: Expression::Binary {
                    left: Box::new(Expression::Variable("x".to_owned())),
                    operator: BinaryOperator::Less,
                    right: Box::new(Expression::Literal(Value::Int(10))),
                },
                limit: Expression::Literal(Value::Int(-2)),
                body: vec![],
                limit_body: None,
                else_body: None,
            }),
        ]);
        assert_eq!(
            validate_program(&program),
            Err(CheckError::InvalidLoopLimit(-2))
        );
    }

    #[test]
    fn rejects_break_outside_loop() {
        assert_eq!(
            validate_program(&Program::new(vec![Statement::Break])),
            Err(CheckError::BreakOutsideLoop)
        );
    }

    #[test]
    fn function_declared_in_loop_cannot_break_the_enclosing_loop() {
        let program = Program::new(vec![Statement::While(WhileStatement {
            condition: Expression::Literal(Value::Bool(true)),
            limit: Expression::Literal(Value::Int(1)),
            body: vec![Statement::FunctionDecl(FunctionDecl {
                name: "nested".to_owned(),
                params: vec![],
                param_contracts: vec![],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Break],
            })],
            limit_body: None,
            else_body: None,
        })]);

        assert_eq!(
            validate_program(&program),
            Err(CheckError::BreakOutsideLoop)
        );
    }

    #[test]
    fn vtime_is_scoped_and_flexible() {
        let program = Program::new(vec![
            av_decl("x", ValueType::Int, Expression::Literal(Value::Int(0))),
            Statement::While(WhileStatement {
                condition: Expression::Binary {
                    left: Box::new(Expression::Variable("x".to_owned())),
                    operator: BinaryOperator::Less,
                    right: Box::new(Expression::Literal(Value::Int(10))),
                },
                limit: Expression::Literal(Value::Int(3)),
                body: vec![
                    Statement::VTimeDecl(VTimeDecl {
                        name: "tmp".to_owned(),
                        initial_value: Expression::Literal(Value::Str("a".to_owned())),
                    }),
                    Statement::Assignment(Assignment {
                        name: "tmp".to_owned(),
                        operator: AssignmentOperator::Assign,
                        value: Expression::Literal(Value::Int(1)),
                    }),
                ],
                limit_body: None,
                else_body: None,
            }),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn pick_creates_scoped_vtime_item() {
        let program = Program::new(vec![
            av_decl(
                "text",
                ValueType::Str,
                Expression::Literal(Value::Str("abc".to_owned())),
            ),
            Statement::Pick(PickStatement {
                value: Expression::Variable("text".to_owned()),
                item_name: "ch".to_owned(),
                body: vec![Statement::Out(Expression::Variable("ch".to_owned()))],
            }),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn checks_functions_and_returns() {
        let program = Program::new(vec![
            Statement::FunctionDecl(FunctionDecl {
                name: "normalize".to_owned(),
                params: vec!["raw".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Return(Expression::Variable("raw".to_owned()))],
            }),
            av_decl(
                "result",
                ValueType::Str,
                Expression::Call {
                    name: "normalize".to_owned(),
                    args: vec![Expression::Literal(Value::Str("ok".to_owned()))],
                    arg_names: vec![None],
                },
            ),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn named_call_labels_match_declared_positions() {
        let accepted = Program::new(vec![
            Statement::FunctionDecl(FunctionDecl {
                name: "pair".to_owned(),
                params: vec!["first".to_owned(), "second".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime(), FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Return(Expression::Variable("first".to_owned()))],
            }),
            Statement::VTimeDecl(VTimeDecl {
                name: "value".to_owned(),
                initial_value: Expression::Call {
                    name: "pair".to_owned(),
                    args: vec![
                        Expression::Literal(Value::Int(1)),
                        Expression::Literal(Value::Int(2)),
                    ],
                    arg_names: vec![None, Some("second".to_owned())],
                },
            }),
        ]);
        assert_eq!(validate_program(&accepted), Ok(()));

        let rejected = Program::new(vec![
            Statement::FunctionDecl(FunctionDecl {
                name: "pair".to_owned(),
                params: vec!["first".to_owned(), "second".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime(), FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Return(Expression::Variable("first".to_owned()))],
            }),
            Statement::VTimeDecl(VTimeDecl {
                name: "value".to_owned(),
                initial_value: Expression::Call {
                    name: "pair".to_owned(),
                    args: vec![
                        Expression::Literal(Value::Int(1)),
                        Expression::Literal(Value::Int(2)),
                    ],
                    arg_names: vec![Some("second".to_owned()), Some("first".to_owned())],
                },
            }),
        ]);
        assert!(matches!(
            validate_program(&rejected),
            Err(CheckError::InvalidOperation(message)) if message.contains("out of order")
        ));
    }

    #[test]
    fn executable_structure_rejects_named_labels_before_bootstrap_erases_them() {
        let program = Program::new(vec![
            Statement::FunctionDecl(FunctionDecl {
                name: "pair".to_owned(),
                params: vec!["first".to_owned(), "second".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime(), FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Return(Expression::Variable("first".to_owned()))],
            }),
            Statement::FunctionDecl(FunctionDecl {
                name: "std::main".to_owned(),
                params: vec![],
                param_contracts: vec![],
                return_contract: FunctionContract::exact(ValueType::Int, ProtectionLevel::Av),
                body: vec![Statement::Return(Expression::Call {
                    name: "pair".to_owned(),
                    args: vec![
                        Expression::Literal(Value::Int(1)),
                        Expression::Literal(Value::Int(2)),
                    ],
                    arg_names: vec![Some("second".to_owned()), Some("first".to_owned())],
                })],
            }),
        ]);
        assert!(matches!(
            validate_executable_structure(&program),
            Err(CheckError::InvalidOperation(message)) if message.contains("out of order")
        ));
    }

    #[test]
    fn function_parameters_shadow_values_but_not_function_calls() {
        let program = Program::new(vec![
            av_decl(
                "value",
                ValueType::Str,
                Expression::Literal(Value::Str("global".to_owned())),
            ),
            Statement::FunctionDecl(FunctionDecl {
                name: "increment".to_owned(),
                params: vec!["value".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Return(Expression::Binary {
                    left: Box::new(Expression::Variable("value".to_owned())),
                    operator: BinaryOperator::Add,
                    right: Box::new(Expression::Literal(Value::Int(1))),
                })],
            }),
            Statement::FunctionDecl(FunctionDecl {
                name: "apply".to_owned(),
                params: vec!["increment".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Return(Expression::Call {
                    name: "increment".to_owned(),
                    args: vec![Expression::Variable("increment".to_owned())],
                    arg_names: vec![None],
                })],
            }),
        ]);

        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn shadowed_absolutes_are_not_valid_absolute_operation_targets() {
        let shadowed_secretup = Program::new(vec![
            av_decl("value", ValueType::Int, Expression::Literal(Value::Int(1))),
            Statement::FunctionDecl(FunctionDecl {
                name: "promote".to_owned(),
                params: vec!["value".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::SecretUp("value".to_owned())],
            }),
        ]);
        assert_eq!(
            validate_program(&shadowed_secretup),
            Err(CheckError::InvalidAssignmentTarget("value".to_owned()))
        );

        let shadowed_info_target = Program::new(vec![
            av_decl(
                "metadata",
                ValueType::Str,
                Expression::Literal(Value::Str(String::new())),
            ),
            decl(
                "master_key",
                VariableKind::Sasv,
                ValueType::Int,
                Expression::Literal(Value::Int(1)),
            ),
            Statement::FunctionDecl(FunctionDecl {
                name: "inspect".to_owned(),
                params: vec!["metadata".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::InfoAssignment(InfoAssignment {
                    type_target: "metadata".to_owned(),
                    protection_target: "metadata".to_owned(),
                    source: "master_key".to_owned(),
                })],
            }),
        ]);
        assert_eq!(
            validate_program(&shadowed_info_target),
            Err(CheckError::InvalidAssignmentTarget("metadata".to_owned()))
        );

        let shadowed_self = Program::new(vec![
            av_decl("value", ValueType::Int, Expression::Literal(Value::Int(1))),
            Statement::FunctionDecl(FunctionDecl {
                name: "same".to_owned(),
                params: vec!["value".to_owned()],
                param_contracts: vec![FunctionContract::anys_vtime()],
                return_contract: FunctionContract::anys_vtime(),
                body: vec![Statement::Return(Expression::SelfCheck("value".to_owned()))],
            }),
        ]);
        assert_eq!(
            validate_program(&shadowed_self),
            Err(CheckError::InvalidOperation(
                "`=self=` is only available for absolute variables".to_owned()
            ))
        );
    }

    #[test]
    fn rejects_return_outside_function() {
        assert_eq!(
            validate_program(&Program::new(vec![Statement::Return(Expression::None)])),
            Err(CheckError::ReturnOutsideFunction)
        );
    }

    #[test]
    fn checks_conversions_as_typed_values() {
        let program = Program::new(vec![av_decl(
            "x",
            ValueType::Int,
            Expression::Call {
                name: "int".to_owned(),
                args: vec![Expression::Literal(Value::Str("123".to_owned()))],
                arg_names: vec![None],
            },
        )]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn secretup_only_moves_up() {
        let program = Program::new(vec![
            av_decl(
                "token",
                ValueType::Str,
                Expression::Literal(Value::Str("raw".to_owned())),
            ),
            Statement::SecretUp("token".to_owned()),
            Statement::SecretUp("token".to_owned()),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn supports_list_literals_and_tagged_elements() {
        let program = Program::new(vec![Statement::ListDecl(ListDecl {
            name: "items".to_owned(),
            elements: vec![
                ListElement {
                    value: Expression::Literal(Value::Int(1)),
                    protection: Some(ProtectionLevel::Sasv),
                },
                ListElement {
                    value: Expression::Literal(Value::Str("abc".to_owned())),
                    protection: Some(ProtectionLevel::Asv),
                },
            ],
        })]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn list_mutations_require_named_targets_and_track_vtime_protection() {
        let protected_vtime = Program::new(vec![
            Statement::VTimeDecl(VTimeDecl {
                name: "items".to_owned(),
                initial_value: Expression::ListLiteral(vec![ListElement {
                    value: Expression::Literal(Value::Int(1)),
                    protection: None,
                }]),
            }),
            decl(
                "hidden",
                VariableKind::Asv,
                ValueType::Int,
                Expression::Literal(Value::Int(2)),
            ),
            Statement::AddToList {
                list_name: "items".to_owned(),
                element: ListElement {
                    value: Expression::Variable("hidden".to_owned()),
                    protection: None,
                },
            },
            Statement::Out(Expression::Variable("items".to_owned())),
        ]);
        assert!(matches!(
            validate_program(&protected_vtime),
            Err(CheckError::SecretExpressionDenied(_))
        ));

        let temporary_pop = Program::new(vec![Statement::VTimeDecl(VTimeDecl {
            name: "item".to_owned(),
            initial_value: Expression::Call {
                name: "pop".to_owned(),
                args: vec![Expression::ListLiteral(vec![ListElement {
                    value: Expression::Literal(Value::Int(1)),
                    protection: None,
                }])],
                arg_names: vec![None],
            },
        })]);
        assert_eq!(
            validate_program(&temporary_pop),
            Err(CheckError::InvalidOperation(
                "pop(list) requires a named List or VTime target".to_owned()
            ))
        );

        let expression_add = Program::new(vec![Statement::VTimeDecl(VTimeDecl {
            name: "result".to_owned(),
            initial_value: Expression::Call {
                name: "add".to_owned(),
                args: vec![
                    Expression::ListLiteral(vec![]),
                    Expression::Literal(Value::Int(1)),
                ],
                arg_names: vec![None, None],
            },
        })]);
        assert_eq!(
            validate_program(&expression_add),
            Err(CheckError::InvalidOperation(
                "add(list, value) is only valid as a statement".to_owned()
            ))
        );

        let protected_set = Program::new(vec![
            Statement::ListDecl(ListDecl {
                name: "items".to_owned(),
                elements: vec![ListElement {
                    value: Expression::Literal(Value::Int(1)),
                    protection: None,
                }],
            }),
            Statement::SetListElement {
                list_name: "items".to_owned(),
                index: Expression::Literal(Value::Int(-1)),
                element: ListElement {
                    value: Expression::Literal(Value::Int(2)),
                    protection: Some(ProtectionLevel::Asv),
                },
            },
            Statement::Out(Expression::Variable("items".to_owned())),
        ]);
        assert!(matches!(
            validate_program(&protected_set),
            Err(CheckError::SecretExpressionDenied(_))
        ));

        let protected_alias = Program::new(vec![
            Statement::ListDecl(ListDecl {
                name: "values".to_owned(),
                elements: vec![ListElement {
                    value: Expression::Literal(Value::Int(1)),
                    protection: None,
                }],
            }),
            Statement::VTimeDecl(VTimeDecl {
                name: "alias".to_owned(),
                initial_value: Expression::Variable("values".to_owned()),
            }),
            decl(
                "hidden",
                VariableKind::Asv,
                ValueType::Int,
                Expression::Literal(Value::Int(2)),
            ),
            Statement::AddToList {
                list_name: "alias".to_owned(),
                element: ListElement {
                    value: Expression::Variable("hidden".to_owned()),
                    protection: None,
                },
            },
            Statement::Out(Expression::Call {
                name: "get".to_owned(),
                args: vec![
                    Expression::Variable("values".to_owned()),
                    Expression::Literal(Value::Int(1)),
                ],
                arg_names: vec![None, None],
            }),
        ]);
        // Element labels are resolved after the indexed lookup.  The checker
        // must allow the alias expression here so a public element can still
        // be selected; runtime protection rejects the secret element itself.
        assert_eq!(validate_program(&protected_alias), Ok(()));

        let expression_set = Program::new(vec![Statement::VTimeDecl(VTimeDecl {
            name: "result".to_owned(),
            initial_value: Expression::Call {
                name: "set".to_owned(),
                args: vec![
                    Expression::ListLiteral(vec![]),
                    Expression::Literal(Value::Int(0)),
                    Expression::Literal(Value::Int(1)),
                ],
                arg_names: vec![None, None, None],
            },
        })]);
        assert_eq!(
            validate_program(&expression_set),
            Err(CheckError::InvalidOperation(
                "set(list, index, value) is only valid as a statement".to_owned()
            ))
        );
    }

    #[test]
    fn blocks_secret_vtime_to_av_assignment() {
        let program = Program::new(vec![
            decl(
                "secret_value",
                VariableKind::Asv,
                ValueType::Str,
                Expression::Literal(Value::Str("s".to_owned())),
            ),
            Statement::VTimeDecl(VTimeDecl {
                name: "item".to_owned(),
                initial_value: Expression::Variable("secret_value".to_owned()),
            }),
            av_decl(
                "public",
                ValueType::Str,
                Expression::Variable("item".to_owned()),
            ),
        ]);
        assert_eq!(
            validate_program(&program),
            Err(CheckError::ProtectionDowngrade {
                name: "public".to_owned(),
                source: ProtectionLevel::Asv,
                target: ProtectionLevel::Av,
            })
        );
    }

    #[test]
    fn compound_assignment_preserves_vtime_protection() {
        let program = Program::new(vec![
            decl(
                "hidden",
                VariableKind::Asv,
                ValueType::Int,
                Expression::Literal(Value::Int(4)),
            ),
            Statement::VTimeDecl(VTimeDecl {
                name: "temporary".to_owned(),
                initial_value: Expression::Variable("hidden".to_owned()),
            }),
            Statement::Assignment(Assignment {
                name: "temporary".to_owned(),
                operator: AssignmentOperator::AddAssign,
                value: Expression::Literal(Value::Int(1)),
            }),
            av_decl(
                "stolen",
                ValueType::Int,
                Expression::Variable("temporary".to_owned()),
            ),
        ]);

        assert_eq!(
            validate_program(&program),
            Err(CheckError::ProtectionDowngrade {
                name: "stolen".to_owned(),
                source: ProtectionLevel::Asv,
                target: ProtectionLevel::Av,
            })
        );
    }

    #[test]
    fn allows_secret_vtime_to_sasv_assignment() {
        let program = Program::new(vec![
            decl(
                "secret_value",
                VariableKind::Asv,
                ValueType::Str,
                Expression::Literal(Value::Str("s".to_owned())),
            ),
            Statement::VTimeDecl(VTimeDecl {
                name: "item".to_owned(),
                initial_value: Expression::Variable("secret_value".to_owned()),
            }),
            decl(
                "sealed",
                VariableKind::Sasv,
                ValueType::Str,
                Expression::Variable("item".to_owned()),
            ),
        ]);
        assert_eq!(validate_program(&program), Ok(()));
    }

    #[test]
    fn enforces_base_library_exclusions() {
        let excluded_len = Program::new(vec![
            Statement::Exclude {
                symbol: "len".to_owned(),
                library: "base".to_owned(),
            },
            Statement::Out(Expression::Call {
                name: "len".to_owned(),
                args: vec![Expression::Literal(Value::Str("APL".to_owned()))],
                arg_names: vec![None],
            }),
        ]);
        assert_eq!(
            validate_program(&excluded_len),
            Err(CheckError::ExcludedSymbol {
                library: "base".to_owned(),
                symbol: "len".to_owned(),
            })
        );

        let excluded_pick = Program::new(vec![
            Statement::Exclude {
                symbol: "pick".to_owned(),
                library: "base".to_owned(),
            },
            Statement::Pick(PickStatement {
                value: Expression::Literal(Value::Str("A".to_owned())),
                item_name: "item".to_owned(),
                body: vec![],
            }),
        ]);
        assert_eq!(
            validate_program(&excluded_pick),
            Err(CheckError::ExcludedSymbol {
                library: "base".to_owned(),
                symbol: "pick".to_owned(),
            })
        );

        let nested = Program::new(vec![Statement::If(IfStatement {
            condition: Expression::Literal(Value::Bool(true)),
            body: vec![Statement::Include("base".to_owned())],
            else_if_branches: vec![],
            else_body: None,
        })]);
        assert_eq!(
            validate_program(&nested),
            Err(CheckError::CompositionDirectiveNotTopLevel)
        );
    }

    #[test]
    fn rejects_invalid_library_composition() {
        assert_eq!(
            validate_program(&Program::new(vec![Statement::Include("math".to_owned())])),
            Err(CheckError::UnknownLibrary("math".to_owned()))
        );
        assert_eq!(
            validate_program(&Program::new(vec![Statement::Exclude {
                symbol: "missing".to_owned(),
                library: "base".to_owned(),
            }])),
            Err(CheckError::UnknownLibrarySymbol {
                library: "base".to_owned(),
                symbol: "missing".to_owned(),
            })
        );
        assert_eq!(
            validate_program(&Program::new(vec![
                Statement::Include("base".to_owned()),
                Statement::Include("base".to_owned()),
            ])),
            Err(CheckError::DuplicateInclude("base".to_owned()))
        );
    }

    #[test]
    fn composition_does_not_remove_prelude_dependencies() {
        let prelude = Program::new(vec![Statement::FunctionDecl(FunctionDecl {
            name: "base.helper".to_owned(),
            params: vec!["value".to_owned()],
            param_contracts: vec![FunctionContract::anys_vtime()],
            return_contract: FunctionContract::anys_vtime(),
            body: vec![Statement::Return(Expression::Call {
                name: "len".to_owned(),
                args: vec![Expression::Variable("value".to_owned())],
                arg_names: vec![None],
            })],
        })]);
        let program = Program::new(vec![
            Statement::Exclude {
                symbol: "len".to_owned(),
                library: "base".to_owned(),
            },
            Statement::Out(Expression::Literal(Value::Int(1))),
        ]);

        assert_eq!(validate_program_with_prelude(&prelude, &program), Ok(()));

        let program = Program::new(vec![
            Statement::Exclude {
                symbol: "len".to_owned(),
                library: "base".to_owned(),
            },
            Statement::Out(Expression::Call {
                name: "len".to_owned(),
                args: vec![Expression::Literal(Value::Str("APL".to_owned()))],
                arg_names: vec![None],
            }),
        ]);
        assert_eq!(
            validate_program_with_prelude(&prelude, &program),
            Err(CheckError::ExcludedSymbol {
                library: "base".to_owned(),
                symbol: "len".to_owned(),
            })
        );
    }

    #[test]
    fn executable_requires_std_main_and_qualified_standard_calls() {
        let main = |call_name: &str| {
            Program::new(vec![Statement::FunctionDecl(FunctionDecl {
                name: "std::main".to_owned(),
                params: Vec::new(),
                param_contracts: Vec::new(),
                return_contract: FunctionContract::exact(ValueType::Int, ProtectionLevel::Av),
                body: vec![
                    Statement::VTimeDecl(VTimeDecl {
                        name: "value".to_owned(),
                        initial_value: Expression::Call {
                            name: call_name.to_owned(),
                            args: vec![Expression::Literal(Value::Str("7".to_owned()))],
                            arg_names: vec![None],
                        },
                    }),
                    Statement::Return(Expression::Literal(Value::Int(0))),
                ],
            })])
        };

        assert_eq!(validate_executable_program(&main("std::int")), Ok(()));
        assert_eq!(
            validate_executable_program(&main("int")),
            Err(CheckError::StandardPrefixRequired("int".to_owned()))
        );
        assert_eq!(
            validate_executable_program(&Program::new(Vec::new())),
            Err(CheckError::MissingMain)
        );

        let mut opened = main("int");
        opened
            .statements
            .insert(0, Statement::UsingNamespace("std".to_owned()));
        assert_eq!(validate_executable_program(&opened), Ok(()));
    }

    #[test]
    fn rejects_empty_and_overlapping_match_patterns() {
        let program_with = |patterns: Vec<MatchPattern>| {
            Program::new(vec![Statement::Match(MatchStatement {
                value: Expression::Literal(Value::Int(2)),
                cases: patterns
                    .into_iter()
                    .map(|pattern| MatchCase {
                        patterns: vec![pattern],
                        body: Vec::new(),
                    })
                    .collect(),
                default_body: None,
            })])
        };

        assert_eq!(
            validate_program(&program_with(vec![MatchPattern::InclusiveRange {
                start: Expression::Literal(Value::Int(3)),
                end: Expression::Literal(Value::Int(1)),
            }])),
            Err(CheckError::InvalidMatchRange)
        );
        assert_eq!(
            validate_program(&program_with(vec![
                MatchPattern::Value(Expression::Literal(Value::Int(2))),
                MatchPattern::InclusiveRange {
                    start: Expression::Literal(Value::Int(1)),
                    end: Expression::Literal(Value::Int(3)),
                },
            ])),
            Err(CheckError::OverlappingMatchPattern)
        );
        assert_eq!(
            validate_program(&program_with(vec![
                MatchPattern::InclusiveRange {
                    start: Expression::Literal(Value::Int(1)),
                    end: Expression::Literal(Value::Int(3)),
                },
                MatchPattern::InclusiveRange {
                    start: Expression::Literal(Value::Int(3)),
                    end: Expression::Literal(Value::Int(5)),
                },
            ])),
            Err(CheckError::OverlappingMatchPattern)
        );
        assert_eq!(
            validate_program(&program_with(vec![
                MatchPattern::Value(Expression::Literal(Value::Int(2))),
                MatchPattern::Value(Expression::Literal(Value::Int(2))),
            ])),
            Err(CheckError::OverlappingMatchPattern)
        );
    }

    #[test]
    fn checks_thread_body_against_private_and_station_fields() {
        let station = |name: &str, fields: Vec<StationFieldDecl>, links: Vec<&str>| {
            Statement::StationDecl(StationDecl {
                name: name.to_owned(),
                fields,
                links: links.into_iter().map(str::to_owned).collect(),
            })
        };
        let inbox = station(
            "inbox",
            vec![StationFieldDecl {
                access: StationAccess::Write,
                declaration: Box::new(av_decl(
                    "payload",
                    ValueType::Int,
                    Expression::Literal(Value::Int(7)),
                )),
            }],
            vec![],
        );
        let depot = station("depot", vec![], vec!["inbox"]);
        let worker = Statement::ThreadDecl(ThreadDecl {
            name: "worker".to_owned(),
            fields: vec![av_decl(
                "count",
                ValueType::Int,
                Expression::Literal(Value::Int(1)),
            )],
            start: "depot".to_owned(),
            body: vec![
                Statement::Go {
                    destination: "inbox".to_owned(),
                    guard: Some(Expression::Binary {
                        left: Box::new(Expression::Variable("payload".to_owned())),
                        operator: BinaryOperator::Equal,
                        right: Box::new(Expression::Literal(Value::Int(7))),
                    }),
                },
                Statement::Assignment(Assignment {
                    name: "count".to_owned(),
                    operator: AssignmentOperator::AddAssign,
                    value: Expression::Variable("payload".to_owned()),
                }),
                Statement::Assignment(Assignment {
                    name: "count".to_owned(),
                    operator: AssignmentOperator::AddAssign,
                    value: Expression::Variable("shared".to_owned()),
                }),
            ],
        });

        let shared = av_decl("shared", ValueType::Int, Expression::Literal(Value::Int(2)));
        assert_eq!(validate_program(&Program::new(vec![shared, depot, inbox, worker])), Ok(()));
        assert!(matches!(
            validate_program(&Program::new(vec![Statement::Go {
                destination: "inbox".to_owned(),
                guard: None,
            }])),
            Err(CheckError::InvalidOperation(message)) if message == "go requires a thread body"
        ));
    }
}
