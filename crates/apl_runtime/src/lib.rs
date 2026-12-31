use apl_core::{
    validate_thread_body_declarations, AssignmentOperator, BinaryOperator, Expression, FunctionDecl, InfoAssignment, Program,
    ProtectionLevel, Statement, ThreadDecl, StationAccess, StationDecl, UnaryOperator, Value as AstValue, ValueType, VariableKind,
};
use apl_crypto::{sha1, sha256, sha3_384, sha512};
use apl_raw_memory::{
    AbiSignature, Descriptor, RawMemoryTable, ScopePolicy, State as RawMemoryState,
    DESCRIPTOR_MAGIC,
};
use apl_windows::WindowsHost;
use apl_threads::{Continuation as TrainContinuation, Engine as TrainEngine, Guard as TrainGuard, PoolRun, PoolRunReport, TrainId, TrainState, TrainStep};
#[cfg(windows)]
use native_tls::{TlsConnector, TlsStream};
#[cfg(target_os = "linux")]
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    env,
    fs,
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    process::{Command, Stdio},
    sync::{atomic::{AtomicI64, Ordering}, Arc, RwLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RESOURCE_URI_PREFIX: &str = "resource://";
const RESOURCE_ROOT_ENV: &str = "APL_RESOURCE_ROOT";

fn normalize_resource_name(name: &str) -> Result<String, RuntimeError> {
    if name.is_empty() || name.contains('\0') {
        return Err(RuntimeError::Message(
            "resource name must not be empty or contain NUL".to_owned(),
        ));
    }
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.split('/').next().is_some_and(|part| part.ends_with(':')) {
        return Err(RuntimeError::Message(format!(
            "resource name `{name}` must be relative"
        )));
    }
    let mut parts = Vec::new();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                return Err(RuntimeError::Message(format!(
                    "resource name `{name}` may not contain `..`"
                )))
            }
            value => parts.push(value),
        }
    }
    if parts.is_empty() {
        return Err(RuntimeError::Message(format!(
            "resource name `{name}` must not be empty"
        )));
    }
    Ok(parts.join("/"))
}

fn portable_resource_path(path: &str) -> Result<Option<std::path::PathBuf>, RuntimeError> {
    if !path.starts_with(RESOURCE_URI_PREFIX) {
        return Ok(None);
    }
    let raw_name = &path[RESOURCE_URI_PREFIX.len()..];
    let name = if raw_name.is_empty() {
        String::new()
    } else {
        normalize_resource_name(raw_name)?
    };
    let Some(root) = env::var_os(RESOURCE_ROOT_ENV) else {
        return Ok(None);
    };
    Ok(Some(std::path::PathBuf::from(root).join(name.replace('/', std::path::MAIN_SEPARATOR_STR))))
}

fn utc_datetime_fields() -> Result<[i64; 7], &'static str> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock is before the Unix epoch")?;
    let seconds = i64::try_from(elapsed.as_secs()).map_err(|_| "system time is out of range")?;
    let days = seconds / 86_400;
    let second_of_day = seconds % 86_400;

    let shifted_days = days
        .checked_add(719_468)
        .ok_or("system time is out of range")?;
    let era = if shifted_days >= 0 {
        shifted_days / 146_097
    } else {
        (shifted_days - 146_096) / 146_097
    };
    let day_of_era = shifted_days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = month_part + if month_part < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);

    Ok([
        year,
        month,
        day,
        second_of_day / 3_600,
        second_of_day / 60 % 60,
        second_of_day % 60,
        i64::from(elapsed.subsec_millis()),
    ])
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunOutput {
    pub stdout: String,
}

/// Output from completed trains is retained even if another train fails or parks.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadRunReport {
    pub output: RunOutput,
    pub errors: Vec<String>,
    pub parked: Vec<(String, String)>,
    pub waits: Vec<String>,
}

impl ThreadRunReport {
    fn into_result(self) -> Result<RunOutput, RuntimeError> {
        if let Some(error) = self.errors.into_iter().next() {
            return Err(RuntimeError::Message(format!("train error: {error}")));
        }
        if !self.parked.is_empty() {
            let waits = self.waits.join(", ");
            return Err(RuntimeError::Message(format!("all runnable trains finished; parked: {waits}")));
        }
        Ok(self.output)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum IrRunReport {
    Ordinary(RunOutput),
    Threaded(ThreadRunReport),
}

#[derive(Debug, Default)]
struct TimerState {
    accumulated: Duration,
    started_at: Option<Instant>,
}

impl TimerState {
    fn start(&mut self) -> Result<(), &'static str> {
        if self.started_at.is_some() {
            return Err("timer is already running");
        }
        self.started_at = Some(Instant::now());
        Ok(())
    }

    fn stop(&mut self) -> Result<(), &'static str> {
        let Some(started_at) = self.started_at else {
            return Err("timer is not running");
        };
        let accumulated = self
            .accumulated
            .checked_add(started_at.elapsed())
            .ok_or("timer duration overflow")?;
        self.accumulated = accumulated;
        self.started_at = None;
        Ok(())
    }

    fn elapsed(&self) -> Result<Duration, &'static str> {
        match self.started_at {
            Some(started_at) => self
                .accumulated
                .checked_add(started_at.elapsed())
                .ok_or("timer duration overflow"),
            None => Ok(self.accumulated),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NumberedInputArguments {
    values: BTreeMap<usize, String>,
    named_values: BTreeMap<String, String>,
}

impl NumberedInputArguments {
    /// Construct the runtime binding map from pairs already validated by the
    /// APL launch layer.  Runtime execution should not decide whether a flag
    /// is legal; it only consumes this normalized representation.
    pub fn from_validated_pairs(
        slots: impl IntoIterator<Item = (usize, String)>,
        named: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        Self {
            values: slots.into_iter().collect(),
            named_values: named.into_iter().collect(),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, &str)> {
        self.values
            .iter()
            .map(|(index, value)| (*index, value.as_str()))
    }

    pub fn iter_named(&self) -> impl Iterator<Item = (&str, &str)> {
        self.named_values.iter().map(|(name, value)| (name.as_str(), value.as_str()))
    }
}

pub fn parse_numbered_input_arguments(
    arguments: &[String],
) -> Result<NumberedInputArguments, String> {
    let mut values = BTreeMap::new();
    let mut named_values = BTreeMap::new();
    let mut cursor = 0;

    while cursor < arguments.len() {
        let flag = &arguments[cursor];
        let Some(name) = flag.strip_prefix('-') else {
            return Err(format!(
                "expected an input flag such as `-1` or `-name`, got `{flag}`"
            ));
        };
        let Some(value) = arguments.get(cursor + 1) else {
            return Err(format!("input flag `{flag}` requires a value"));
        };
        if name.chars().all(|ch| ch.is_ascii_digit()) {
            let index = name.parse::<usize>().ok().filter(|index| *index > 0)
                .ok_or_else(|| format!("invalid numbered input flag `{flag}`"))?;
            if values.insert(index, value.clone()).is_some() {
                return Err(format!("duplicate input flag `-{index}`"));
            }
        } else if name.chars().next().is_some_and(|ch| ch == '_' || ch.is_ascii_alphabetic())
            && name.chars().all(|ch| ch == '_' || ch.is_ascii_alphanumeric()) {
            if named_values.insert(name.to_owned(), value.clone()).is_some() {
                return Err(format!("duplicate input flag `-{name}`"));
            }
        } else {
            return Err(format!("invalid input flag `{flag}`"));
        }
        cursor += 2;
    }

    Ok(NumberedInputArguments { values, named_values })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugSourceLocation {
    pub path: Vec<usize>,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugVariable {
    pub name: String,
    pub value: String,
    pub protection: ProtectionLevel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugSnapshot {
    pub location: DebugSourceLocation,
    pub call_stack: Vec<String>,
    pub variables: Vec<DebugVariable>,
    pub stdout: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugAction {
    Continue,
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RuntimeError {
    Message(String),
    Failed(String),
    FailedWithCode { message: String, code: i32 },
}

impl RuntimeError {
    fn in_function(self, name: &str) -> Self {
        match self {
            Self::Message(message) => Self::Message(format!("{message}\n  in `{name}`")),
            Self::Failed(message) => Self::Failed(message),
            Self::FailedWithCode { message, code } => Self::FailedWithCode { message, code },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledProgram {
    entry: BlockId,
    functions: HashMap<String, CompiledFunction>,
    blocks: Vec<CompiledBlock>,
    code: Vec<StatementOp>,
    source_locations: Vec<Option<DebugSourceLocation>>,
}

/// Stackless execution plan: each segment ends before a `go`, so a train can
/// release its worker and resume at the next segment after admission.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledTrainPlan {
    pub name: String,
    pub start: String,
    fields: BlockId,
    segments: Vec<CompiledTrainSegment>,
    resumable_body: Option<BlockId>,
    blocks: Vec<CompiledBlock>,
    code: Vec<StatementOp>,
    functions: HashMap<String, CompiledFunction>,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledTrainSegment {
    station: String,
    body: BlockId,
    transition: Option<(String, Option<CompiledExpression>)>,
}

struct TrainStationStorage {
    absolute: HashMap<String, AbsoluteSlot>,
    lists: HashMap<String, RuntimeValue>,
    read_only: BTreeSet<String>,
}

struct TrainExecutionContext {
    station_fields: BTreeSet<String>,
    read_only: BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TrainCompositeId {
    List(usize),
    Dict(usize),
}

struct TrainBaggage {
    runtime: Runtime<'static, 'static>,
    segment: usize,
    frames: Vec<TrainFrame>,
}

struct TrainFrame {
    block: BlockFrame,
    kind: TrainFrameKind,
}

enum TrainFrameKind {
    Root,
    Scoped,
    Loop { continue_pc: usize, break_pc: usize },
    Pick { items: Vec<RuntimeValue>, next: usize, item_name: String, body: BlockId },
}

enum TrainProgress {
    Move(String, Option<CompiledExpression>),
    Join(i64),
    Recover(i64, String, String),
    Finish,
}

static NEXT_TRAIN_HANDLE: AtomicI64 = AtomicI64::new(1);

/// Owns the private state of a cancelled train until the host moves its cargo
/// to a free station or drops the recovery object.
pub struct RecoveredTrainBaggage {
    name: String,
    runtime: Runtime<'static, 'static>,
}

impl RecoveredTrainBaggage {
    pub fn train_name(&self) -> &str { &self.name }
    pub fn stdout(&self) -> &str { &self.runtime.stdout }
}

pub struct TrainSession {
    engine: TrainEngine<TrainStationStorage, TrainBaggage>,
    first_train_id: Option<TrainId>,
    train_names: HashMap<TrainId, String>,
    train_order: Vec<TrainId>,
    station_ids: HashMap<String, apl_threads::StationId>,
    plans: Arc<RwLock<HashMap<String, Arc<CompiledTrainPlan>>>>,
}

impl TrainSession {
    pub fn new(
        plan: CompiledTrainPlan,
        stations: &[StationDecl],
        input: Vec<String>,
    ) -> Result<Self, RuntimeError> {
        Self::new_with_arguments(plan, stations, input, NumberedInputArguments::default())
    }

    pub fn new_with_arguments(
        plan: CompiledTrainPlan,
        stations: &[StationDecl],
        input: Vec<String>,
        arguments: NumberedInputArguments,
    ) -> Result<Self, RuntimeError> {
        let mut engine = TrainEngine::new();
        let mut station_ids = HashMap::new();
        for station in stations {
            let id = engine.add_station(TrainStationStorage::initialize(station)?)
                .map_err(|error| RuntimeError::Message(format!("station error: {error:?}")))?;
            station_ids.insert(station.name.clone(), id);
        }
        for station in stations {
            for link in &station.links {
                let from = *station_ids.get(&station.name).ok_or_else(|| RuntimeError::Message("missing source station".to_owned()))?;
                let to = *station_ids.get(link).ok_or_else(|| RuntimeError::Message(format!("unknown station `{link}`")))?;
                engine.connect(from, to).map_err(|error| RuntimeError::Message(format!("station error: {error:?}")))?;
            }
        }
        let mut session = Self {
            engine, first_train_id: None, train_names: HashMap::new(), train_order: Vec::new(),
            station_ids, plans: Arc::new(RwLock::new(HashMap::new())),
        };
        session.spawn_train_with_arguments(plan, input, arguments)?;
        Ok(session)
    }

    /// Starts another virtual train on the same station graph. Its private VM
    /// state and input are independent of every train already in the session.
    pub fn spawn_train(&mut self, plan: CompiledTrainPlan, input: Vec<String>) -> Result<TrainId, RuntimeError> {
        self.spawn_train_with_arguments(plan, input, NumberedInputArguments::default())
    }

    pub fn spawn_train_with_arguments(
        &mut self,
        plan: CompiledTrainPlan,
        input: Vec<String>,
        arguments: NumberedInputArguments,
    ) -> Result<TrainId, RuntimeError> {
        for segment in &plan.segments {
            if !self.station_ids.contains_key(&segment.station) {
                return Err(RuntimeError::Message(format!("train plan uses unknown station `{}`", segment.station)));
            }
            if let Some((destination, _)) = &segment.transition {
                if !self.station_ids.contains_key(destination) {
                    return Err(RuntimeError::Message(format!("train plan uses unknown station `{destination}`")));
                }
            }
        }
        let baggage = initialize_train_baggage(&plan, input.clone(), arguments.clone())?;
        let start = *self.station_ids.get(&plan.start).ok_or_else(|| RuntimeError::Message(format!("unknown station `{}`", plan.start)))?;
        let name = plan.name.clone();
        let plan = Arc::new(plan);
        {
            let mut plans = self.plans.write().expect("train plan registry is available");
            if let Some(existing) = plans.get(&name) {
                if **existing != *plan {
                    return Err(RuntimeError::Message(format!("train `{name}` has a different registered plan")));
                }
            } else {
                plans.insert(name.clone(), Arc::clone(&plan));
            }
        }
        let continuation = train_continuation(
            plan, Arc::new(self.station_ids.clone()), Arc::clone(&self.plans), input, arguments,
        );
        let train_id = self.engine.spawn(
            start,
            baggage,
            None,
            continuation,
        ).map_err(|error| RuntimeError::Message(format!("train spawn error: {error:?}")))?;
        if self.first_train_id.is_none() {
            self.first_train_id = Some(train_id);
        }
        self.train_names.insert(train_id, name);
        self.train_order.push(train_id);
        Ok(train_id)
    }

    pub fn run_workers(&mut self, worker_count: usize) -> Result<PoolRun, RuntimeError> {
        let report = self.run_workers_report(worker_count)?;
        if let Some(error) = report.errors.into_iter().next() {
            return Err(RuntimeError::Message(format!("train error: {error:?}")));
        }
        Ok(report.status)
    }

    /// Keeps running unrelated trains after a failure and reports every error.
    /// Cancelled trains retain their baggage for one-time recovery.
    pub fn run_workers_report(&mut self, worker_count: usize) -> Result<PoolRunReport, RuntimeError> {
        let report = self.engine.run_workers_report(worker_count);
        for (id, label) in self.engine.drain_spawned() {
            self.train_names.insert(id, label.unwrap_or_else(|| "<unnamed>".to_owned()));
            self.train_order.push(id);
        }
        report.map_err(|error| RuntimeError::Message(format!("train error: {error:?}")))
    }

    pub fn cancelled_train_details(&self) -> Vec<(TrainId, String)> {
        self.train_order.iter().filter_map(|id| {
            if self.engine.scheduler().train_state(*id).ok()? != TrainState::Cancelled {
                return None;
            }
            self.train_names.get(id).map(|name| (*id, name.clone()))
        }).collect()
    }

    /// Resolves an ID returned by APL `threads::spawn` within this session.
    /// The resulting TrainId can be used with host cancellation and recovery.
    pub fn train_id_for_handle(&self, handle: i64) -> Option<TrainId> {
        self.engine.train_id_for_handle(handle)
    }

    /// Inspects the exact spawned instance named by an APL train ID. This
    /// remains available after its baggage has been consumed or recovered.
    pub fn train_state_for_handle(&self, handle: i64) -> Result<TrainState, RuntimeError> {
        let train_id = self.train_id_for_handle(handle)
            .ok_or_else(|| RuntimeError::Message(format!("unknown train ID `{handle}`")))?;
        self.engine.scheduler().train_state(train_id)
            .map_err(|error| RuntimeError::Message(format!("train state error: {error:?}")))
    }

    pub fn station_id(&self, name: &str) -> Option<apl_threads::StationId> {
        self.station_ids.get(name).copied()
    }

    /// Reports trains waiting for station admission or another train. After
    /// `PoolRun::Parked`, none occupies a worker or station.
    pub fn parked_trains(&self) -> Vec<(String, String)> {
        let mut parked = self.parked_train_details().into_iter()
            .map(|(_, name, station)| (name, station)).collect::<Vec<_>>();
        parked.sort();
        parked
    }

    /// Includes the stable ID so two parked instances of the same declared
    /// thread remain distinguishable to the host.
    pub fn parked_train_details(&self) -> Vec<(TrainId, String, String)> {
        self.train_order.iter().filter_map(|id| {
            let station_id = match self.engine.scheduler().train_state(*id).ok()? {
                TrainState::Queued(station) | TrainState::WaitingFor { station, .. } => station,
                _ => return None,
            };
            let station = self.station_ids.iter().find(|(_, candidate)| **candidate == station_id)?.0;
            let name = self.train_names.get(id)?;
            Some((*id, name.clone(), station.clone()))
        }).collect()
    }

    /// Stable waiter and target IDs for trains parked on a join. This lets a
    /// host debugger distinguish a join wait from station admission.
    pub fn join_waits(&self) -> Vec<(TrainId, TrainId)> {
        self.train_order.iter().filter_map(|id| {
            let TrainState::WaitingFor { target, .. } = self.engine.scheduler().train_state(*id).ok()? else {
                return None;
            };
            Some((*id, target))
        }).collect()
    }

    /// Descriptions for CLI and other diagnostics; join waits name their
    /// target rather than presenting the current station as the wait reason.
    pub fn parked_wait_descriptions(&self) -> Vec<String> {
        self.train_order.iter().filter_map(|id| {
            let name = self.train_names.get(id)?;
            match self.engine.scheduler().train_state(*id).ok()? {
                TrainState::Queued(station_id) => {
                    let station = self.station_ids.iter()
                        .find(|(_, candidate)| **candidate == station_id)?.0;
                    Some(format!("`{name}` waits for `{station}`"))
                }
                TrainState::WaitingFor { target, .. } => {
                    let target_name = self.train_names.get(&target)?;
                    Some(format!("`{name}` waits for train `{target_name}` ({target:?})"))
                }
                _ => None,
            }
        }).collect()
    }

    /// Applies a host event to a writable scalar field of a free station.
    /// A parked train can become eligible on the next `run_workers` call.
    pub fn set_station_field(&mut self, station: &str, field: &str, value: AstValue) -> Result<(), RuntimeError> {
        let station_id = *self.station_ids.get(station)
            .ok_or_else(|| RuntimeError::Message(format!("unknown station `{station}`")))?;
        let result = self.engine.with_free_station(station_id, |storage| {
            if storage.read_only.contains(field) {
                return Err(RuntimeError::Message(format!("station field `{field}` is read-only")));
            }
            let slot = storage.absolute.get_mut(field)
                .ok_or_else(|| RuntimeError::Message(format!("unknown scalar field `{field}` at station `{station}`")))?;
            let value = RuntimeValue::from_ast(value);
            if !value.matches_type(slot.value_type) {
                return Err(RuntimeError::Message(format!("wrong type for station field `{field}`")));
            }
            let protection = variable_kind_protection(slot.kind);
            if value.effective_protection() > protection {
                return Err(RuntimeError::Message(format!("refusing to downgrade protection of `{field}`")));
            }
            slot.current = value.with_protection(protection);
            Ok(())
        }).map_err(|error| RuntimeError::Message(format!("station event error: {error:?}")))?;
        result
    }

    /// Empties a writable field of a free station. This is useful when a host
    /// intends to deposit recovered cargo into a slot initialized with `[]`.
    pub fn clear_station_field(&mut self, station: &str, field: &str) -> Result<(), RuntimeError> {
        let station_id = *self.station_ids.get(station)
            .ok_or_else(|| RuntimeError::Message(format!("unknown station `{station}`")))?;
        self.engine.with_free_station(station_id, |storage| {
            if storage.read_only.contains(field) {
                return Err(RuntimeError::Message(format!("station field `{field}` is read-only")));
            }
            if let Some(slot) = storage.absolute.get_mut(field) {
                slot.current = RuntimeValue::none(variable_kind_protection(slot.kind));
                return Ok(());
            }
            if let Some(slot) = storage.lists.get_mut(field) {
                *slot = RuntimeValue::none(slot.effective_protection());
                return Ok(());
            }
            Err(RuntimeError::Message(format!("unknown field `{field}` at station `{station}`")))
        }).map_err(|error| RuntimeError::Message(format!("station event error: {error:?}")))?
    }

    pub fn cancel_train(&mut self, train_id: TrainId) -> Result<(), RuntimeError> {
        self.engine.cancel(train_id)
            .map_err(|error| RuntimeError::Message(format!("train cancel error: {error:?}")))
    }

    /// Cancels the exact instance identified by APL `threads::spawn`.
    pub fn cancel_train_handle(&mut self, handle: i64) -> Result<(), RuntimeError> {
        let train_id = self.train_id_for_handle(handle)
            .ok_or_else(|| RuntimeError::Message(format!("unknown train ID `{handle}`")))?;
        self.cancel_train(train_id)
    }

    /// Recovery consumes a cancelled train's private state exactly once.
    pub fn recover_cancelled_baggage(&mut self, train_id: TrainId) -> Result<Option<RecoveredTrainBaggage>, RuntimeError> {
        let baggage = self.engine.recover_cancelled_baggage(train_id)
            .map_err(|error| RuntimeError::Message(format!("train recovery error: {error:?}")))?;
        Ok(baggage.map(|baggage| RecoveredTrainBaggage {
            name: self.train_names.get(&train_id).cloned().unwrap_or_else(|| "<unnamed>".to_owned()),
            runtime: baggage.runtime,
        }))
    }

    /// Recovers the private state of a cancelled APL-spawned train once.
    pub fn recover_cancelled_baggage_handle(&mut self, handle: i64) -> Result<Option<RecoveredTrainBaggage>, RuntimeError> {
        let train_id = self.train_id_for_handle(handle)
            .ok_or_else(|| RuntimeError::Message(format!("unknown train ID `{handle}`")))?;
        self.recover_cancelled_baggage(train_id)
    }

    /// Transfers one recovered private slot to an empty writable field of a
    /// free station. Failed checks leave both slots unchanged.
    pub fn deposit_recovered_slot(
        &mut self,
        baggage: &mut RecoveredTrainBaggage,
        source: &str,
        station: &str,
        destination: &str,
    ) -> Result<(), RuntimeError> {
        let station_id = *self.station_ids.get(station)
            .ok_or_else(|| RuntimeError::Message(format!("unknown station `{station}`")))?;
        self.engine.with_free_station(station_id, |storage| {
            train_deposit_recovered_slot(&mut baggage.runtime, storage, source, destination)
        }).map_err(|error| RuntimeError::Message(format!("station event error: {error:?}")))?
    }

    pub fn take_output(&mut self) -> Result<Option<RunOutput>, RuntimeError> {
        self.take_output_for(self.first_train_id.expect("session has an initial train"))
    }

    pub fn take_output_for(&mut self, train_id: TrainId) -> Result<Option<RunOutput>, RuntimeError> {
        self.engine.take_finished_baggage(train_id)
            .map(|baggage| baggage.map(|baggage| RunOutput { stdout: baggage.runtime.stdout }))
            .map_err(|error| RuntimeError::Message(format!("train result error: {error:?}")))
    }

    pub fn take_all_output(&mut self) -> Result<RunOutput, RuntimeError> {
        let mut stdout = String::new();
        for id in self.train_order.clone() {
            let output = self.take_output_for(id)?.ok_or_else(||
                RuntimeError::Message("train output was already taken".to_owned()))?;
            stdout.push_str(&output.stdout);
        }
        Ok(RunOutput { stdout })
    }

    /// Collects successful trains only, leaving cancelled baggage available
    /// for recovery and queued trains available for a later worker-pool run.
    pub fn take_completed_output(&mut self) -> Result<RunOutput, RuntimeError> {
        let mut stdout = String::new();
        for id in self.train_order.clone() {
            if self.engine.scheduler().train_state(id)
                .map_err(|error| RuntimeError::Message(format!("train result error: {error:?}")))?
                == TrainState::Finished
            {
                if let Some(output) = self.take_output_for(id)? {
                    stdout.push_str(&output.stdout);
                }
            }
        }
        Ok(RunOutput { stdout })
    }
}

fn train_deposit_recovered_slot(
    baggage: &mut Runtime<'_, '_>,
    storage: &mut TrainStationStorage,
    source: &str,
    destination: &str,
) -> Result<(), RuntimeError> {
    let source_value = baggage.train_field_value(source)?;
    if matches!(source_value.data, RuntimeData::None) {
        return Err(RuntimeError::Message(format!("source slot `{source}` is empty")));
    }
    if train_value_has_composite_id(&source_value, &baggage.tainted_station_ids) {
        return Err(RuntimeError::Message(format!("source slot `{source}` retains a station-owned view")));
    }
    if !train_transferable_value(&source_value) {
        return Err(RuntimeError::Message(format!("source slot `{source}` contains non-transferable identity")));
    }
    let source_protection = baggage.absolute.get(source)
        .map(|slot| variable_kind_protection(slot.kind))
        .unwrap_or_else(|| source_value.effective_protection());
    if storage.read_only.contains(destination) {
        return Err(RuntimeError::Message(format!("station field `{destination}` is read-only")));
    }
    if let Some(slot) = storage.absolute.get_mut(destination) {
        if !matches!(slot.current.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` is occupied")));
        }
        if !source_value.matches_type(slot.value_type) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` has the wrong type")));
        }
        let protection = variable_kind_protection(slot.kind);
        if source_value.effective_protection() > protection {
            return Err(RuntimeError::Message(format!("refusing to downgrade protection of `{destination}`")));
        }
        let moved = baggage.train_replace_slot(source, RuntimeValue::none(source_protection));
        slot.current = moved.with_protection(protection);
        return Ok(());
    }
    if let Some(slot) = storage.lists.get_mut(destination) {
        if !matches!(slot.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` is occupied")));
        }
        if !matches!(source_value.data, RuntimeData::List(_)) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` requires List")));
        }
        let protection = slot.effective_protection().max(source_value.effective_protection());
        let moved = baggage.train_replace_slot(source, RuntimeValue::none(source_protection));
        *slot = moved.with_protection(protection);
        return Ok(());
    }
    Err(RuntimeError::Message(format!("unknown station field `{destination}`")))
}

fn initialize_train_baggage(
    plan: &CompiledTrainPlan,
    input: Vec<String>,
    arguments: NumberedInputArguments,
) -> Result<TrainBaggage, RuntimeError> {
    let mut runtime = Runtime::new_with_arguments(input, arguments);
    runtime.program = Some(ProgramHandle::Shared(plan.shared_program()));
    if !matches!(runtime.exec_active_block(plan.fields)?, Flow::None) {
        return Err(RuntimeError::Message("thread fields cannot terminate execution".to_owned()));
    }
    runtime.promote_declared_lists();
    let frames = plan.resumable_body.map(|body| vec![TrainFrame {
        block: train_block_frame(&plan.blocks, body), kind: TrainFrameKind::Root,
    }]).unwrap_or_default();
    Ok(TrainBaggage { runtime, segment: 0, frames })
}

fn train_continuation(
    plan: Arc<CompiledTrainPlan>,
    route_ids: Arc<HashMap<String, apl_threads::StationId>>,
    plans: Arc<RwLock<HashMap<String, Arc<CompiledTrainPlan>>>>,
    input: Vec<String>,
    arguments: NumberedInputArguments,
) -> TrainContinuation<TrainStationStorage, TrainBaggage> {
    let program = plan.shared_program();
    Box::new(move |baggage, station| {
        let progress = if plan.resumable_body.is_some() {
            execute_resumable_train(&mut baggage.runtime, &mut baggage.frames, station)
        } else {
            let segment = &plan.segments[baggage.segment];
            execute_train_segment(&mut baggage.runtime, station, segment.body).and_then(|flow| match flow {
                Flow::None => {
                    if let Some((destination, guard)) = &segment.transition {
                        baggage.segment += 1;
                        Ok(TrainProgress::Move(destination.clone(), guard.clone()))
                    } else {
                        Ok(TrainProgress::Finish)
                    }
                }
                Flow::Stop => Ok(TrainProgress::Finish),
                _ => Err(RuntimeError::Message("thread body has invalid control flow".to_owned())),
            })
        };
        let mut step = match progress {
            Ok(TrainProgress::Move(destination, guard)) => {
                let destination = route_ids[&destination];
                let guard = guard.map(|expression| train_guard(Arc::clone(&program), expression));
                TrainStep::Move { destination, guard }
            }
            Ok(TrainProgress::Join(target)) => TrainStep::JoinHandle {
                target,
                on_resume: Box::new(move |baggage: &mut TrainBaggage, status| {
                    baggage.runtime.train_joined_status.insert(target, status);
                }),
            },
            Ok(TrainProgress::Recover(target, source, destination)) => TrainStep::RecoverHandle {
                target,
                operation: Box::new(move |baggage: &mut TrainBaggage, station: &mut TrainStationStorage| {
                    train_deposit_recovered_slot(&mut baggage.runtime, station, &source, &destination)
                        .map_err(|error| format!("{error:?}"))
                }),
            },
            Ok(TrainProgress::Finish) => TrainStep::Finish,
            Err(error) => TrainStep::Fail(format!("{error:?}")),
        };
        if matches!(step, TrainStep::Fail(_)) {
            baggage.runtime.train_spawns.clear();
            baggage.runtime.train_cancels.clear();
            return step;
        }
        for target in std::mem::take(&mut baggage.runtime.train_cancels).into_iter().rev() {
            step = TrainStep::CancelHandle { target, then: Box::new(step) };
        }
        for (name, handle) in std::mem::take(&mut baggage.runtime.train_spawns).into_iter().rev() {
            let child_plan = match plans.read().expect("train plan registry is available").get(&name).cloned() {
                Some(plan) => plan,
                None => return TrainStep::Fail(format!("unknown thread `{name}`")),
            };
            let child_baggage = match initialize_train_baggage(&child_plan, input.clone(), arguments.clone()) {
                Ok(baggage) => baggage,
                Err(error) => return TrainStep::Fail(format!("cannot spawn `{name}`: {error:?}")),
            };
            let start = route_ids[&child_plan.start];
            let continuation = train_continuation(
                child_plan, Arc::clone(&route_ids), Arc::clone(&plans), input.clone(), arguments.clone(),
            );
            step = TrainStep::Spawn {
                start, baggage: child_baggage, guard: None, label: Some(name), handle: Some(handle), continuation,
                then: Box::new(step),
            };
        }
        step
    })
}

/// Validates and lowers a station/thread program with an optional std::main
/// initializer. Other top-level constructs require the regular compiler pipeline.
pub fn compile_thread_program(program: &Program) -> Result<(Vec<StationDecl>, Vec<CompiledTrainPlan>), RuntimeError> {
    apl_core::validate_station_graph(&program.statements)
        .map_err(|error| RuntimeError::Message(format!("thread check error: {error:?}")))?;
    let mut stations = Vec::new();
    let mut threads = Vec::new();
    let mut functions = Vec::new();
    let mut globals = Vec::new();
    for statement in &program.statements {
        match statement {
            Statement::StationDecl(station) => stations.push(station.clone()),
            Statement::ThreadDecl(thread) => threads.push(thread),
            Statement::FunctionDecl(function) => functions.push(function),
            Statement::VariableDecl(_) | Statement::InferredDecl { .. } | Statement::ListDecl(_) | Statement::DictDecl(_) => globals.push(statement),
            _ => return Err(RuntimeError::Message("standalone thread execution accepts only station, thread, function, and per-train global declarations".to_owned())),
        }
    }
    let mut global_names = BTreeSet::new();
    for global in &globals {
        let name = train_decl_name(global).expect("global declaration has a name");
        if !global_names.insert(name) {
            return Err(RuntimeError::Message(format!("duplicate train global `{name}`")));
        }
    }
    if threads.is_empty() {
        return Err(RuntimeError::Message("thread program has no threads".to_owned()));
    }
    if let Some(main) = functions.iter().find(|function| function.name == "std::main") {
        let declarations = Program::new(functions.iter()
            .map(|function| Statement::FunctionDecl((*function).clone()))
            .collect());
        apl_core::validate_executable_structure(&declarations)
            .map_err(|error| RuntimeError::Message(format!("thread main check error: {error:?}")))?;
        if main.return_contract != apl_core::FunctionContract::exact(ValueType::Int, ProtectionLevel::Av) {
            return Err(RuntimeError::Message("thread main check error: std::main must return AVInt".to_owned()));
        }
    }
    let thread_names = threads.iter().map(|thread| thread.name.as_str()).collect::<BTreeSet<_>>();
    for thread in &threads {
        for statement in thread.fields.iter().chain(&thread.body) {
            train_visit_statement(statement, &mut |expression| train_validate_spawn_expression(expression, &thread_names))?;
        }
    }
    for function in &functions {
        for statement in &function.body {
            train_visit_statement(statement, &mut |expression| train_validate_spawn_expression(expression, &thread_names))?;
        }
    }
    let plans = threads.into_iter().map(|thread| compile_train_plan_with_functions(thread, &stations, &functions, &globals))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((stations, plans))
}

fn train_validate_spawn_expression(expression: &Expression, names: &BTreeSet<&str>) -> Result<(), RuntimeError> {
    match expression {
        Expression::Call { name, args, .. } => {
            if name == "threads::spawn" {
                if args.len() != 1 {
                    return Err(RuntimeError::Message("threads::spawn expects one thread name".to_owned()));
                }
                if let Expression::Literal(AstValue::Str(target)) = &args[0] {
                    if !names.contains(target.as_str()) {
                        return Err(RuntimeError::Message(format!("unknown thread `{target}`")));
                    }
                }
            }
            for arg in args { train_validate_spawn_expression(arg, names)?; }
        }
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. } | Expression::Unpack(inner) =>
            train_validate_spawn_expression(inner, names)?,
        Expression::Binary { left, right, .. } => {
            train_validate_spawn_expression(left, names)?;
            train_validate_spawn_expression(right, names)?;
        }
        Expression::Index { target, index } => {
            train_validate_spawn_expression(target, names)?;
            train_validate_spawn_expression(index, names)?;
        }
        Expression::Slice { target, start, end, step } => {
            train_validate_spawn_expression(target, names)?;
            for part in [start, end, step].into_iter().flatten() {
                train_validate_spawn_expression(part, names)?;
            }
        }
        Expression::ListLiteral(elements) => {
            for element in elements { train_validate_spawn_expression(&element.value, names)?; }
        }
        Expression::Literal(_) | Expression::None | Expression::Input | Expression::NamedInput(_) | Expression::SecretInput
        | Expression::Variable(_) | Expression::SelfCheck(_) => {}
    }
    Ok(())
}

fn train_visit_statement(
    statement: &Statement,
    visit: &mut impl FnMut(&Expression) -> Result<(), RuntimeError>,
) -> Result<(), RuntimeError> {
    let mut expressions: Vec<&Expression> = Vec::new();
    let mut bodies: Vec<&[Statement]> = Vec::new();
    match statement {
        Statement::VariableDecl(decl) => expressions.push(&decl.initial_value),
        Statement::InferredDecl { initial_value, .. } => expressions.push(initial_value),
        Statement::VTimeDecl(decl) => expressions.push(&decl.initial_value),
        Statement::ListDecl(decl) => expressions.extend(decl.elements.iter().map(|item| &item.value)),
        Statement::DictDecl(decl) => {
            for entry in &decl.entries {
                expressions.push(&entry.value);
                expressions.extend(entry.reserves.iter());
            }
        }
        Statement::Assignment(assignment) => expressions.push(&assignment.value),
        Statement::SetDictElement { key, value, .. } => expressions.extend([key, value]),
        Statement::AddToList { element, .. } => expressions.push(&element.value),
        Statement::SetListElement { index, element, .. } => expressions.extend([index, &element.value]),
        Statement::Expression(expr) | Statement::Out(expr) | Statement::Fail(expr) | Statement::Return(expr) => expressions.push(expr),
        Statement::Stop(expr) => expressions.extend(expr.iter()),
        Statement::ErrorReturn { message, code } => expressions.extend([message, code]),
        Statement::If(branches) => {
            expressions.push(&branches.condition);
            bodies.push(&branches.body);
            for branch in &branches.else_if_branches {
                expressions.push(&branch.condition);
                bodies.push(&branch.body);
            }
            bodies.extend(branches.else_body.as_deref());
        }
        Statement::While(loop_body) => {
            expressions.extend([&loop_body.condition, &loop_body.limit]);
            bodies.push(&loop_body.body);
            bodies.extend(loop_body.limit_body.as_deref());
            bodies.extend(loop_body.else_body.as_deref());
        }
        Statement::Match(branches) => {
            expressions.push(&branches.value);
            for case in &branches.cases {
                for pattern in &case.patterns {
                    match pattern {
                        apl_core::MatchPattern::Value(value) => expressions.push(value),
                        apl_core::MatchPattern::InclusiveRange { start, end } => expressions.extend([start, end]),
                    }
                }
                bodies.push(&case.body);
            }
            bodies.extend(branches.default_body.as_deref());
        }
        Statement::Pick(pick) => { expressions.push(&pick.value); bodies.push(&pick.body); }
        Statement::Go { guard, .. } => expressions.extend(guard.iter()),
        _ => {}
    }
    for expression in expressions { visit(expression)?; }
    for body in bodies {
        for statement in body { train_visit_statement(statement, visit)?; }
    }
    Ok(())
}

fn train_suspending_calls_in_expression(expression: &Expression, call: &str) -> usize {
    match expression {
        Expression::Call { name, args, .. } => {
            usize::from(name == call)
                + args.iter().map(|arg| train_suspending_calls_in_expression(arg, call)).sum::<usize>()
        }
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. }
        | Expression::Unpack(inner) => train_suspending_calls_in_expression(inner, call),
        Expression::Binary { left, right, .. } | Expression::Index { target: left, index: right } =>
            train_suspending_calls_in_expression(left, call) + train_suspending_calls_in_expression(right, call),
        Expression::Slice { target, start, end, step } => {
            train_suspending_calls_in_expression(target, call)
                + [start, end, step].into_iter().flatten()
                    .map(|part| train_suspending_calls_in_expression(part, call)).sum::<usize>()
        }
        Expression::ListLiteral(elements) => elements.iter()
            .map(|element| train_suspending_calls_in_expression(&element.value, call)).sum(),
        Expression::Literal(_) | Expression::None | Expression::Input | Expression::NamedInput(_) | Expression::SecretInput
        | Expression::Variable(_) | Expression::SelfCheck(_) => 0,
    }
}

fn train_valid_suspending_statements(body: &[Statement], call: &str, arity: usize) -> Result<usize, RuntimeError> {
    let mut count = 0;
    for statement in body {
        if let Statement::Expression(Expression::Call { name, args, .. }) = statement {
            if name == call {
                if args.len() != arity {
                    return Err(RuntimeError::Message(format!("{call} expects {arity} arguments")));
                }
                count += 1;
                continue;
            }
        }
        let mut nested = Vec::new();
        match statement {
            Statement::If(branches) => {
                nested.push(branches.body.as_slice());
                nested.extend(branches.else_if_branches.iter().map(|branch| branch.body.as_slice()));
                nested.extend(branches.else_body.as_deref());
            }
            Statement::While(loop_body) => {
                nested.push(loop_body.body.as_slice());
                nested.extend(loop_body.limit_body.as_deref());
                nested.extend(loop_body.else_body.as_deref());
            }
            Statement::Match(branches) => {
                nested.extend(branches.cases.iter().map(|case| case.body.as_slice()));
                nested.extend(branches.default_body.as_deref());
            }
            Statement::Pick(pick) => nested.push(pick.body.as_slice()),
            _ => {}
        }
        for statements in nested {
            count += train_valid_suspending_statements(statements, call, arity)?;
        }
    }
    Ok(count)
}

fn train_validate_suspending_usage(body: &[Statement], allow: bool, call: &str, arity: usize) -> Result<bool, RuntimeError> {
    let mut total = 0;
    for statement in body {
        train_visit_statement(statement, &mut |expression| {
            total += train_suspending_calls_in_expression(expression, call);
            Ok(())
        })?;
    }
    let valid = if allow { train_valid_suspending_statements(body, call, arity)? } else { 0 };
    if total != valid {
        return Err(RuntimeError::Message(format!(
            "{call} must be a standalone statement in a train body"
        )));
    }
    Ok(valid != 0)
}

fn train_check_slot_calls(
    body: &[Statement],
    station_name: &str,
    private: &BTreeSet<&str>,
    stations: &[StationDecl],
) -> Result<(), RuntimeError> {
    let station = stations.iter().find(|station| station.name == station_name)
        .ok_or_else(|| RuntimeError::Message(format!("unknown station `{station_name}`")))?;
    let fields = station.fields.iter().filter_map(|field| train_decl_name(&field.declaration))
        .collect::<BTreeSet<_>>();
    for statement in body {
        train_visit_statement(statement, &mut |expression| train_validate_slot_expression(expression, private, &fields))?;
    }
    Ok(())
}

fn train_validate_slot_expression(
    expression: &Expression,
    private: &BTreeSet<&str>,
    station: &BTreeSet<&str>,
) -> Result<(), RuntimeError> {
    match expression {
        Expression::Call { name, args, .. } => {
            if name == "threads::recover" {
                if args.len() != 3 {
                    return Err(RuntimeError::Message("threads::recover expects train ID, source name, and station slot".to_owned()));
                }
                let Expression::Variable(destination) = &args[2] else {
                    return Err(RuntimeError::Message("threads::recover requires a named station destination".to_owned()));
                };
                if !station.contains(destination.as_str()) {
                    return Err(RuntimeError::Message(format!("threads::recover destination `{destination}` is not a field of the current station")));
                }
            }
            if matches!(name.as_str(), "threads::clear" | "threads::copy" | "threads::take" | "threads::put" | "threads::snapshot") {
                let expected = if name == "threads::clear" { 1 } else { 2 };
                if args.len() != expected {
                    return Err(RuntimeError::Message(format!("{name} expects {expected} named slot(s)")));
                }
                let slots = args.iter().map(|arg| match arg {
                    Expression::Variable(name) => Ok(name.as_str()),
                    _ => Err(RuntimeError::Message(format!("{name} expects named slots"))),
                }).collect::<Result<Vec<_>, _>>()?;
                if name == "threads::clear" {
                    if !private.contains(slots[0]) && !station.contains(slots[0]) {
                        return Err(RuntimeError::Message(format!("{name} uses unknown slot `{}`", slots[0])));
                    }
                } else if !private.contains(slots[0]) || !station.contains(slots[1]) {
                    return Err(RuntimeError::Message(format!("{name} requires a private first slot and a field of the current station second")));
                }
            }
            for arg in args { train_validate_slot_expression(arg, private, station)?; }
        }
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. } | Expression::Unpack(inner) =>
            train_validate_slot_expression(inner, private, station)?,
        Expression::Binary { left, right, .. } | Expression::Index { target: left, index: right } => {
            train_validate_slot_expression(left, private, station)?;
            train_validate_slot_expression(right, private, station)?;
        }
        Expression::Slice { target, start, end, step } => {
            train_validate_slot_expression(target, private, station)?;
            for part in [start, end, step].into_iter().flatten() {
                train_validate_slot_expression(part, private, station)?;
            }
        }
        Expression::ListLiteral(elements) => {
            for element in elements { train_validate_slot_expression(&element.value, private, station)?; }
        }
        _ => {}
    }
    Ok(())
}

/// Runs all declared trains on a bounded worker pool. The returned output is
/// collected in declaration order so the CLI result is stable across schedules.
pub fn run_thread_program(program: &Program, input: Vec<String>, worker_count: usize) -> Result<RunOutput, RuntimeError> {
    run_thread_program_with_arguments(program, input, &[], worker_count)
}

pub fn run_thread_program_with_arguments(
    program: &Program,
    input: Vec<String>,
    arguments: &[String],
    worker_count: usize,
) -> Result<RunOutput, RuntimeError> {
    run_thread_program_report_with_arguments(program, input, arguments, worker_count)?.into_result()
}

pub fn run_thread_program_report_with_arguments(
    program: &Program,
    input: Vec<String>,
    arguments: &[String],
    worker_count: usize,
) -> Result<ThreadRunReport, RuntimeError> {
    let numbered_arguments = parse_numbered_input_arguments(arguments)
        .map_err(|message| RuntimeError::Message(format!("input argument error: {message}")))?;
    run_thread_program_report_with_numbered_arguments(program, input, numbered_arguments, worker_count)
}

pub fn run_thread_program_report_with_numbered_arguments(
    program: &Program,
    input: Vec<String>,
    numbered_arguments: NumberedInputArguments,
    worker_count: usize,
) -> Result<ThreadRunReport, RuntimeError> {
    let (stations, mut plans) = compile_thread_program(program)?;
    let initial_output = if program.statements.iter().any(|statement| matches!(statement,
        Statement::FunctionDecl(function) if function.name == "std::main")) {
        run_thread_main(program, input.clone(), numbered_arguments.clone())?
    } else {
        RunOutput { stdout: String::new() }
    };
    let first = plans.remove(0);
    let mut session = TrainSession::new_with_arguments(first, &stations, input.clone(), numbered_arguments.clone())?;
    for plan in plans {
        session.spawn_train_with_arguments(plan, input.clone(), numbered_arguments.clone())?;
    }
    let report = session.run_workers_report(worker_count)?;
    let completed_output = session.take_completed_output()?;
    Ok(ThreadRunReport {
        output: RunOutput { stdout: initial_output.stdout + &completed_output.stdout },
        errors: report.errors.into_iter().map(|error| format!("{error:?}")).collect(),
        parked: session.parked_trains(),
        waits: session.parked_wait_descriptions(),
    })
}

fn run_thread_main(
    program: &Program,
    input: Vec<String>,
    arguments: NumberedInputArguments,
) -> Result<RunOutput, RuntimeError> {
    let declarations = Program::new(program.statements.iter().filter(|statement|
        matches!(statement, Statement::FunctionDecl(_) | Statement::VariableDecl(_) | Statement::InferredDecl { .. }
            | Statement::ListDecl(_) | Statement::DictDecl(_))).cloned().collect());
    let compiled = compile_program_without_main_call(&declarations)?;
    let main = compiled.functions.get("std::main")
        .ok_or_else(|| RuntimeError::Message("thread main is missing".to_owned()))?;
    let mut runtime = Runtime::new_with_arguments(input, arguments);
    runtime.program = Some(ProgramHandle::Borrowed(&compiled));
    match runtime.exec_active_block(compiled.entry)? {
        Flow::None => {},
        _ => return Err(RuntimeError::Message("train global initializer cannot control program flow".to_owned())),
    }
    let result = runtime.with_scope(|runtime| runtime.exec_active_block(main.body))?;
    match result {
        Flow::Return(value) if matches!(value.data, RuntimeData::Int(_))
            && value.effective_protection() == ProtectionLevel::Av =>
                Ok(RunOutput { stdout: runtime.stdout }),
        Flow::Return(_) => Err(RuntimeError::Message("std::main must return a public Int".to_owned())),
        _ => Err(RuntimeError::Message("std::main did not return an Int".to_owned())),
    }
}

fn train_guard(
    program: Arc<CompiledProgram>,
    expression: CompiledExpression,
) -> TrainGuard<TrainStationStorage, TrainBaggage> {
    let names = expression.ops.iter().filter_map(|op| match op {
        ExpressionOp::LoadVariable(name) | ExpressionOp::SelfCheck(name)
        | ExpressionOp::IndexNamed(name) => Some(name.clone()),
        _ => None,
    }).collect::<BTreeSet<_>>();
    Box::new(move |baggage, station| {
        let mut runtime = Runtime::new(vec![]);
        runtime.program = Some(ProgramHandle::Shared(Arc::clone(&program)));
        for name in &names {
            if let Some(slot) = baggage.runtime.absolute.get(name) {
                runtime.absolute.insert(name.clone(), slot.clone());
            }
            if let Some(value) = baggage.runtime.lists.get(name) {
                runtime.lists.insert(name.clone(), value.clone());
            }
            if let Some(slot) = station.absolute.get(name) {
                runtime.absolute.insert(name.clone(), slot.clone());
            }
            if let Some(value) = station.lists.get(name) {
                runtime.lists.insert(name.clone(), value.clone());
            }
        }
        runtime.eval_bool(&expression).map_err(|error| format!("{error:?}"))
    })
}

impl TrainStationStorage {
    fn initialize(station: &StationDecl) -> Result<Self, RuntimeError> {
        let fields = station.fields.iter().map(|field| (*field.declaration).clone()).collect();
        let program = compile_program(&Program::new(fields))?;
        let mut runtime = Runtime::new(vec![]);
        runtime.run(&program)?;
        runtime.promote_declared_lists();
        Ok(Self {
            absolute: std::mem::take(&mut runtime.absolute),
            lists: std::mem::take(&mut runtime.lists),
            read_only: station.fields.iter().filter(|field| field.access == StationAccess::Read)
                .filter_map(|field| train_decl_name(&field.declaration).map(str::to_owned)).collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledFunction {
    params: Vec<String>,
    param_contracts: Vec<apl_core::FunctionContract>,
    return_contract: apl_core::FunctionContract,
    body: BlockId,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledBlock {
    start: usize,
    end: usize,
}

type BlockId = usize;

#[derive(Debug, Clone, PartialEq)]
enum StatementOp {
    VariableDecl(CompiledVariableDecl),
    InferredDecl { name: String, initial_value: CompiledExpression },
    ListDecl(CompiledListDecl),
    DictDecl(CompiledDictDecl),
    SetDictElement { dict_name: String, key: CompiledExpression, value: CompiledExpression },
    VTimeDecl(CompiledVTimeDecl),
    Assignment(CompiledAssignment),
    InfoAssignment(InfoAssignment),
    AddToList {
        list_name: String,
        element: CompiledListElement,
    },
    SetListElement {
        list_name: String,
        index: CompiledExpression,
        element: CompiledListElement,
    },
    Expression(CompiledExpression),
    SecretUp(String),
    Out(CompiledExpression),
    Stop(Option<CompiledExpression>),
    Fail(CompiledExpression),
    ErrorReturn {
        message: CompiledExpression,
        code: CompiledExpression,
    },
    Return(CompiledExpression),
    TrainGo { destination: String, guard: Option<CompiledExpression> },
    Jump {
        target_pc: usize,
    },
    JumpIfFalse {
        condition: CompiledExpression,
        target_pc: usize,
    },
    ExecScopedBlock(BlockId),
    LoopCheck {
        condition: CompiledExpression,
        limit: CompiledExpression,
        normal_exit_pc: usize,
        limit_exit_pc: usize,
        else_exit_pc: usize,
    },
    ExecLoopBody {
        body: BlockId,
        continue_pc: usize,
        break_pc: usize,
    },
    Pick {
        value: CompiledExpression,
        item_name: String,
        body: BlockId,
    },
    Match {
        value: CompiledExpression,
        cases: Vec<(Vec<CompiledMatchPattern>, BlockId)>,
        default_body: Option<BlockId>,
    },
    SecretVisibleProjection {
        source: CompiledExpression,
        source_name: String,
        value_type: ValueType,
        bounds: Option<(CompiledExpression, CompiledExpression)>,
        body: BlockId,
    },
    TimedIf {
        branches: Vec<(CompiledExpression, BlockId)>,
        else_body: BlockId,
    },
    SetVisibleValue(CompiledExpression),
    Break,
    Continue,
}

#[derive(Debug, Clone, PartialEq)]
enum CompiledMatchPattern {
    Value(CompiledExpression),
    InclusiveRange {
        start: CompiledExpression,
        end: CompiledExpression,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledVariableDecl {
    kind: VariableKind,
    value_type: ValueType,
    name: String,
    initial_value: CompiledExpression,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledListDecl {
    name: String,
    elements: Vec<CompiledListElement>,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledDictDecl {
    name: String,
    entries: Vec<CompiledDictEntry>,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledDictEntry {
    key: String,
    kind: VariableKind,
    value_type: ValueType,
    value: CompiledExpression,
    reserves: Vec<CompiledExpression>,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledVTimeDecl {
    name: String,
    initial_value: CompiledExpression,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledAssignment {
    name: String,
    operator: AssignmentOperator,
    value: CompiledExpression,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledListElement {
    value: CompiledExpression,
    protection: Option<ProtectionLevel>,
}

#[derive(Debug, Clone, PartialEq)]
struct CompiledExpression {
    ops: Vec<ExpressionOp>,
    form: ExpressionForm,
}

#[derive(Debug, Clone, PartialEq)]
enum ExpressionForm {
    Other,
    Input,
    SecretInput,
    Variable(String),
}

#[derive(Debug, Clone, PartialEq)]
enum ExpressionOp {
    PushLiteral(AstValue),
    PushNone,
    ReadInput,
    ReadNamedInput(String),
    ReadSecretInput,
    LoadVariable(String),
    Call {
        name: String,
        arg_count: usize,
        arg_forms: Vec<ExpressionForm>,
    },
    Index,
    IndexNamed(String),
    Slice {
        has_start: bool,
        has_end: bool,
        has_step: bool,
    },
    Unary(UnaryOperator),
    Binary(BinaryOperator),
    SelfCheck(String),
    BuildList(Vec<Option<ProtectionLevel>>),
}

impl From<apl_ir::IrError> for RuntimeError {
    fn from(error: apl_ir::IrError) -> Self {
        Self::Message(format!("IR decode error: {error:?}"))
    }
}

pub fn run_program(program: &Program, input: Vec<String>) -> Result<RunOutput, RuntimeError> {
    let compiled = compile_program(program)?;
    run_compiled_program(&compiled, input)
}

pub fn run_program_with_arguments(
    program: &Program,
    input: Vec<String>,
    arguments: &[String],
) -> Result<RunOutput, RuntimeError> {
    let compiled = compile_program(program)?;
    run_compiled_program_with_arguments(&compiled, input, arguments)
}

pub fn run_program_with_numbered_arguments(
    program: &Program,
    input: Vec<String>,
    arguments: NumberedInputArguments,
) -> Result<RunOutput, RuntimeError> {
    let compiled = compile_program(program)?;
    run_compiled_program_with_numbered_arguments(&compiled, input, arguments)
}

pub fn compile_program(program: &Program) -> Result<CompiledProgram, RuntimeError> {
    compile_program_with_main_call(program, true)
}

fn compile_program_without_main_call(program: &Program) -> Result<CompiledProgram, RuntimeError> {
    compile_program_with_main_call(program, false)
}

fn compile_program_with_main_call(program: &Program, append_main: bool) -> Result<CompiledProgram, RuntimeError> {
    let mut compiler = StatementCompiler::new(&[]);
    let mut functions = HashMap::new();
    let mut entry_statements = Vec::new();
    let mut has_main = false;

    for statement in &program.statements {
        if let Statement::FunctionDecl(function) = statement {
            has_main |= function.name == "std::main";
            if functions
                .insert(
                    function.name.clone(),
                    compiler.compile_function(function, &[])?,
                )
                .is_some()
            {
                return Err(RuntimeError::Message(format!(
                    "duplicate function `{}`",
                    function.name
                )));
            }
        } else {
            entry_statements.push(statement.clone());
        }
    }
    if has_main && append_main {
        entry_statements.push(Statement::Expression(Expression::Call {
            name: "std::main".to_owned(),
            args: Vec::new(),
            arg_names: Vec::new(),
        }));
    }
    let entry = compiler.compile_block(&entry_statements, &[])?;
    Ok(CompiledProgram {
        entry,
        functions,
        blocks: compiler.blocks,
        code: compiler.code,
        source_locations: compiler.compiled_locations,
    })
}

pub fn compile_train_plan(
    thread: &ThreadDecl,
    stations: &[StationDecl],
) -> Result<CompiledTrainPlan, RuntimeError> {
    compile_train_plan_with_functions(thread, stations, &[], &[])
}

fn compile_train_plan_with_functions(
    thread: &ThreadDecl,
    stations: &[StationDecl],
    helpers: &[&FunctionDecl],
    globals: &[&Statement],
) -> Result<CompiledTrainPlan, RuntimeError> {
    let links: HashMap<&str, &[String]> = stations
        .iter()
        .map(|station| (station.name.as_str(), station.links.as_slice()))
        .collect();
    if !links.contains_key(thread.start.as_str()) {
        return Err(RuntimeError::Message(format!(
            "thread `{}` starts at unknown station `{}`",
            thread.name, thread.start
        )));
    }

    let mut compiler = StatementCompiler::new(&[]);
    let mut functions = HashMap::new();
    let station_owners: HashMap<&str, &str> = stations.iter().flat_map(|station| {
        station.fields.iter().filter_map(move |field| {
            train_decl_name(&field.declaration).map(|name| (name, station.name.as_str()))
        })
    }).collect();
    let reserved = station_owners.keys().copied()
        .chain(globals.iter().filter_map(|statement| train_decl_name(statement)))
        .chain(thread.fields.iter().filter_map(train_decl_name))
        .collect::<std::collections::HashSet<_>>();
    for field in &thread.fields {
        if let Some(name) = train_decl_name(field) {
            if globals.iter().any(|global| train_decl_name(global) == Some(name)) {
                return Err(RuntimeError::Message(format!("thread `{}` field `{name}` conflicts with a library global", thread.name)));
            }
        }
    }
    validate_thread_body_declarations(thread, &reserved)
        .map_err(|error| RuntimeError::Message(format!("{error:?}")))?;
    let protected_controls = thread.fields.iter().chain(stations.iter().flat_map(|station| {
        station.fields.iter().map(|field| field.declaration.as_ref())
    })).filter_map(|declaration| match declaration {
        Statement::VariableDecl(decl) if decl.kind != VariableKind::Av => Some(decl.name.as_str()),
        _ => None,
    }).collect::<BTreeSet<_>>();
    if train_body_has_protected_control(&thread.body, &protected_controls) {
        return Err(RuntimeError::Message("secret-dependent train control flow denied".to_owned()));
    }
    for global in globals {
        train_validate_suspending_usage(std::slice::from_ref(*global), false, "threads::join", 1)?;
        train_validate_suspending_usage(std::slice::from_ref(*global), false, "threads::recover", 3)?;
    }
    train_validate_suspending_usage(&thread.fields, false, "threads::join", 1)?;
    train_validate_suspending_usage(&thread.fields, false, "threads::recover", 3)?;
    let has_join = train_validate_suspending_usage(&thread.body, true, "threads::join", 1)?;
    let has_recover = train_validate_suspending_usage(&thread.body, true, "threads::recover", 3)?;
    for function in helpers {
        train_validate_suspending_usage(&function.body, false, "threads::join", 1)?;
        train_validate_suspending_usage(&function.body, false, "threads::recover", 3)?;
        if function.body.iter().any(|statement| train_foreign_field_in_statement(statement, "", &station_owners).is_some()) {
            return Err(RuntimeError::Message(format!("function `{}` cannot access station fields directly", function.name)));
        }
        if function.name == "std::main" { continue; }
        if functions.insert(function.name.clone(), compiler.compile_function(function, &[])?).is_some() {
            return Err(RuntimeError::Message(format!("duplicate function `{}`", function.name)));
        }
    }
    let fields = compiler.compile_block(&globals.iter().map(|statement| (*statement).clone())
        .chain(thread.fields.iter().cloned()).collect::<Vec<_>>(), &[])?;
    if has_join || has_recover || thread.body.iter().any(|statement| !matches!(statement, Statement::Go { .. }) && train_contains_go(statement)) {
        train_validate_resumable_body(thread, stations)?;
        compiler.allow_train_go = true;
        let body = compiler.compile_block(&thread.body, &[])?;
        return Ok(CompiledTrainPlan {
            name: thread.name.clone(), start: thread.start.clone(), fields,
            segments: Vec::new(), resumable_body: Some(body),
            blocks: compiler.blocks, code: compiler.code, functions,
        });
    }
    let mut current = thread.start.clone();
    let private_names: BTreeSet<&str> = globals.iter().filter_map(|statement| train_decl_name(statement))
        .chain(thread.fields.iter().filter_map(train_decl_name)).collect();
    let mut pending = Vec::new();
    let mut segments = Vec::new();
    for statement in &thread.body {
        if let Statement::Go { destination, guard } = statement {
            if guard.as_ref().is_some_and(|expression| !train_guard_is_pure(expression)) {
                return Err(RuntimeError::Message(
                    "go when guard must be a pure expression over train and destination fields".to_owned(),
                ));
            }
            if !links[current.as_str()].contains(destination) {
                return Err(RuntimeError::Message(format!(
                    "thread `{}` cannot go from `{current}` to `{destination}`",
                    thread.name
                )));
            }
            if let Some(expression) = guard {
                let mut allowed = private_names.clone();
                let destination_station = stations.iter().find(|station| station.name == *destination)
                    .ok_or_else(|| RuntimeError::Message(format!("unknown station `{destination}`")))?;
                allowed.extend(destination_station.fields.iter().filter_map(|field| train_decl_name(&field.declaration)));
                if !train_guard_names_allowed(expression, &allowed) {
                    return Err(RuntimeError::Message(format!(
                        "go when may read only private fields and fields of destination `{destination}`"
                    )));
                }
                let mut protected = BTreeSet::new();
                for declaration in thread.fields.iter().chain(destination_station.fields.iter().map(|field| field.declaration.as_ref())) {
                    if let Statement::VariableDecl(decl) = declaration {
                        if decl.kind != VariableKind::Av {
                            protected.insert(decl.name.as_str());
                        }
                    }
                }
                if train_guard_reads_any(expression, &protected) {
                    return Err(RuntimeError::Message("go when cannot depend on ASV or SASV fields".to_owned()));
                }
            }
            train_check_read_only(&pending, &current, stations)?;
            train_check_slot_calls(&pending, &current, &private_names, stations)?;
            let body = compiler.compile_block(&pending, &[])?;
            segments.push(CompiledTrainSegment {
                station: current,
                body,
                transition: Some((destination.clone(), guard.as_ref().map(compile_expression))),
            });
            pending.clear();
            current = destination.clone();
        } else {
            pending.push(statement.clone());
        }
    }
    train_check_read_only(&pending, &current, stations)?;
    train_check_slot_calls(&pending, &current, &private_names, stations)?;
    let body = compiler.compile_block(&pending, &[])?;
    segments.push(CompiledTrainSegment { station: current, body, transition: None });
    Ok(CompiledTrainPlan {
        name: thread.name.clone(),
        start: thread.start.clone(),
        fields,
        segments,
        resumable_body: None,
        blocks: compiler.blocks,
        code: compiler.code,
        functions,
    })
}

fn train_contains_go(statement: &Statement) -> bool {
    match statement {
        Statement::Go { .. } => true,
        Statement::If(branches) => branches.body.iter().any(train_contains_go)
            || branches.else_if_branches.iter().any(|branch| branch.body.iter().any(train_contains_go))
            || branches.else_body.as_ref().is_some_and(|body| body.iter().any(train_contains_go)),
        Statement::While(loop_body) => loop_body.body.iter().any(train_contains_go)
            || loop_body.limit_body.as_ref().is_some_and(|body| body.iter().any(train_contains_go))
            || loop_body.else_body.as_ref().is_some_and(|body| body.iter().any(train_contains_go)),
        Statement::Match(branches) => branches.cases.iter().any(|case| case.body.iter().any(train_contains_go))
            || branches.default_body.as_ref().is_some_and(|body| body.iter().any(train_contains_go)),
        Statement::Pick(pick) => pick.body.iter().any(train_contains_go),
        _ => false,
    }
}

fn train_body_has_protected_control(body: &[Statement], protected: &BTreeSet<&str>) -> bool {
    body.iter().any(|statement| match statement {
        Statement::If(branches) => {
            train_guard_reads_any(&branches.condition, protected)
                || train_body_has_protected_control(&branches.body, protected)
                || branches.else_if_branches.iter().any(|branch| {
                    train_guard_reads_any(&branch.condition, protected)
                        || train_body_has_protected_control(&branch.body, protected)
                })
                || branches.else_body.as_ref().is_some_and(|body|
                    train_body_has_protected_control(body, protected))
        }
        Statement::While(loop_body) => {
            train_guard_reads_any(&loop_body.condition, protected)
                || train_guard_reads_any(&loop_body.limit, protected)
                || train_body_has_protected_control(&loop_body.body, protected)
                || loop_body.limit_body.as_ref().is_some_and(|body|
                    train_body_has_protected_control(body, protected))
                || loop_body.else_body.as_ref().is_some_and(|body|
                    train_body_has_protected_control(body, protected))
        }
        Statement::Match(branches) => {
            train_guard_reads_any(&branches.value, protected)
                || branches.cases.iter().any(|case| {
                    case.patterns.iter().any(|pattern| match pattern {
                        apl_core::MatchPattern::Value(value) => train_guard_reads_any(value, protected),
                        apl_core::MatchPattern::InclusiveRange { start, end } =>
                            train_guard_reads_any(start, protected) || train_guard_reads_any(end, protected),
                    }) || train_body_has_protected_control(&case.body, protected)
                })
                || branches.default_body.as_ref().is_some_and(|body|
                    train_body_has_protected_control(body, protected))
        }
        Statement::Pick(pick) => train_guard_reads_any(&pick.value, protected)
            || train_body_has_protected_control(&pick.body, protected),
        // `go when` has its own station-aware validation below.  Leaving it
        // out of the generic control-flow scan preserves the precise
        // ASV/SASV diagnostic and, importantly, checks nested moves against
        // the destination station's fields rather than treating them as an
        // ordinary local branch.
        Statement::Go { .. } => false,
        _ => false,
    })
}

#[derive(Default)]
struct TrainRouteFlow {
    next: BTreeSet<String>,
    breaks: BTreeSet<String>,
    continues: BTreeSet<String>,
}

impl TrainRouteFlow {
    fn merge(&mut self, other: Self) {
        self.next.extend(other.next);
        self.breaks.extend(other.breaks);
        self.continues.extend(other.continues);
    }
}

fn train_validate_resumable_body(thread: &ThreadDecl, stations: &[StationDecl]) -> Result<(), RuntimeError> {
    let private = thread.fields.iter().filter_map(train_decl_name).collect::<BTreeSet<_>>();
    let initial = BTreeSet::from([thread.start.clone()]);
    let flow = train_route_block(&thread.body, initial, thread, stations, &private)?;
    if !flow.breaks.is_empty() || !flow.continues.is_empty() {
        return Err(RuntimeError::Message("break/continue outside train loop".to_owned()));
    }
    Ok(())
}

fn train_check_at_stations(
    statement: &Statement,
    current: &BTreeSet<String>,
    stations: &[StationDecl],
    private: &BTreeSet<&str>,
) -> Result<(), RuntimeError> {
    for station in current {
        train_check_read_only(std::slice::from_ref(statement), station, stations)?;
        train_check_slot_calls(std::slice::from_ref(statement), station, private, stations)?;
    }
    Ok(())
}

fn train_route_block(
    body: &[Statement],
    mut current: BTreeSet<String>,
    thread: &ThreadDecl,
    stations: &[StationDecl],
    private: &BTreeSet<&str>,
) -> Result<TrainRouteFlow, RuntimeError> {
    let mut flow = TrainRouteFlow::default();
    for statement in body {
        if current.is_empty() { break; }
        let next = train_route_statement(statement, current, thread, stations, private)?;
        current = next.next;
        flow.breaks.extend(next.breaks);
        flow.continues.extend(next.continues);
    }
    flow.next = current;
    Ok(flow)
}

fn train_route_statement(
    statement: &Statement,
    current: BTreeSet<String>,
    thread: &ThreadDecl,
    stations: &[StationDecl],
    private: &BTreeSet<&str>,
) -> Result<TrainRouteFlow, RuntimeError> {
    match statement {
        Statement::Go { destination, guard } => {
            let destination_station = stations.iter().find(|station| station.name == *destination)
                .ok_or_else(|| RuntimeError::Message(format!("unknown station `{destination}`")))?;
            for from in &current {
                let station = stations.iter().find(|station| station.name == *from)
                    .expect("current station exists");
                if !station.links.contains(destination) {
                    return Err(RuntimeError::Message(format!(
                        "thread `{}` cannot go from `{from}` to `{destination}`", thread.name
                    )));
                }
            }
            if let Some(guard) = guard {
                if !train_guard_is_pure(guard) {
                    return Err(RuntimeError::Message("go when guard must be a pure expression over train and destination fields".to_owned()));
                }
                let mut allowed = private.clone();
                allowed.extend(destination_station.fields.iter().filter_map(|field| train_decl_name(&field.declaration)));
                if !train_guard_names_allowed(guard, &allowed) {
                    return Err(RuntimeError::Message(format!("go when may read only private fields and fields of destination `{destination}`")));
                }
                let protected = thread.fields.iter().chain(destination_station.fields.iter().map(|field| field.declaration.as_ref()))
                    .filter_map(|declaration| match declaration {
                        Statement::VariableDecl(decl) if decl.kind != VariableKind::Av => Some(decl.name.as_str()),
                        _ => None,
                    }).collect::<BTreeSet<_>>();
                if train_guard_reads_any(guard, &protected) {
                    return Err(RuntimeError::Message("go when cannot depend on ASV or SASV fields".to_owned()));
                }
            }
            Ok(TrainRouteFlow { next: BTreeSet::from([destination.clone()]), ..Default::default() })
        }
        Statement::If(branches) => {
            train_check_at_stations(&Statement::Expression(branches.condition.clone()), &current, stations, private)?;
            let mut flow = train_route_block(&branches.body, current.clone(), thread, stations, private)?;
            for branch in &branches.else_if_branches {
                train_check_at_stations(&Statement::Expression(branch.condition.clone()), &current, stations, private)?;
                flow.merge(train_route_block(&branch.body, current.clone(), thread, stations, private)?);
            }
            if let Some(body) = &branches.else_body {
                flow.merge(train_route_block(body, current, thread, stations, private)?);
            } else {
                flow.next.extend(current);
            }
            Ok(flow)
        }
        Statement::While(loop_body) => {
            let mut head = current.clone();
            let mut breaks = BTreeSet::new();
            loop {
                train_check_at_stations(&Statement::Expression(loop_body.condition.clone()), &head, stations, private)?;
                train_check_at_stations(&Statement::Expression(loop_body.limit.clone()), &head, stations, private)?;
                let body_flow = train_route_block(&loop_body.body, head.clone(), thread, stations, private)?;
                breaks.extend(body_flow.breaks);
                let mut next_head = current.clone();
                next_head.extend(body_flow.next);
                next_head.extend(body_flow.continues);
                if next_head == head { break; }
                head = next_head;
            }
            let mut flow = TrainRouteFlow { next: head.clone(), ..Default::default() };
            flow.next.extend(breaks);
            if let Some(body) = &loop_body.limit_body {
                flow.merge(train_route_block(body, head, thread, stations, private)?);
            }
            if let Some(body) = &loop_body.else_body {
                flow.merge(train_route_block(body, current, thread, stations, private)?);
            }
            Ok(flow)
        }
        Statement::Match(branches) => {
            train_check_at_stations(&Statement::Expression(branches.value.clone()), &current, stations, private)?;
            let mut flow = TrainRouteFlow::default();
            for case in &branches.cases {
                for pattern in &case.patterns {
                    match pattern {
                        apl_core::MatchPattern::Value(value) =>
                            train_check_at_stations(&Statement::Expression(value.clone()), &current, stations, private)?,
                        apl_core::MatchPattern::InclusiveRange { start, end } => {
                            train_check_at_stations(&Statement::Expression(start.clone()), &current, stations, private)?;
                            train_check_at_stations(&Statement::Expression(end.clone()), &current, stations, private)?;
                        }
                    }
                }
                flow.merge(train_route_block(&case.body, current.clone(), thread, stations, private)?);
            }
            if let Some(body) = &branches.default_body {
                flow.merge(train_route_block(body, current, thread, stations, private)?);
            } else {
                flow.next.extend(current);
            }
            Ok(flow)
        }
        Statement::Pick(pick) => {
            train_check_at_stations(&Statement::Expression(pick.value.clone()), &current, stations, private)?;
            let mut head = current.clone();
            let mut breaks = BTreeSet::new();
            loop {
                let body_flow = train_route_block(&pick.body, head.clone(), thread, stations, private)?;
                breaks.extend(body_flow.breaks);
                let mut next_head = current.clone();
                next_head.extend(body_flow.next);
                next_head.extend(body_flow.continues);
                if next_head == head { break; }
                head = next_head;
            }
            let mut flow = TrainRouteFlow { next: head, ..Default::default() };
            flow.next.extend(breaks);
            Ok(flow)
        }
        _ => {
            train_check_at_stations(statement, &current, stations, private)?;
            let mut flow = TrainRouteFlow::default();
            match statement {
                Statement::Stop(_) | Statement::Fail(_) | Statement::ErrorReturn { .. } | Statement::Return(_) => {}
                Statement::Break => flow.breaks = current,
                Statement::Continue => flow.continues = current,
                _ => flow.next = current,
            }
            Ok(flow)
        }
    }
}

fn train_check_read_only(body: &[Statement], station_name: &str, stations: &[StationDecl]) -> Result<(), RuntimeError> {
    let read_only: BTreeSet<&str> = stations.iter().find(|station| station.name == station_name)
        .ok_or_else(|| RuntimeError::Message(format!("unknown station `{station_name}`")))?
        .fields.iter().filter(|field| field.access == StationAccess::Read)
        .filter_map(|field| train_decl_name(&field.declaration)).collect();
    for statement in body {
        if let Some(name) = train_read_only_write(statement, &read_only) {
            return Err(RuntimeError::Message(format!("station field `{name}` is read-only")));
        }
    }
    let owners: HashMap<&str, &str> = stations.iter().flat_map(|station| {
        station.fields.iter().filter_map(move |field| {
            train_decl_name(&field.declaration).map(|name| (name, station.name.as_str()))
        })
    }).collect();
    for statement in body {
        if let Some(name) = train_foreign_field_in_statement(statement, station_name, &owners) {
            return Err(RuntimeError::Message(format!(
                "station field `{name}` is unavailable outside its owning station"
            )));
        }
    }
    Ok(())
}

fn train_foreign_field_name(name: &str, current: &str, owners: &HashMap<&str, &str>) -> Option<String> {
    owners.get(name).filter(|owner| **owner != current).map(|_| name.to_owned())
}

fn train_foreign_field_in_expression(expression: &Expression, current: &str, owners: &HashMap<&str, &str>) -> Option<String> {
    match expression {
        Expression::Variable(name) | Expression::SelfCheck(name) => train_foreign_field_name(name, current, owners),
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. } | Expression::Unpack(inner) =>
            train_foreign_field_in_expression(inner, current, owners),
        Expression::Binary { left, right, .. } =>
            train_foreign_field_in_expression(left, current, owners)
                .or_else(|| train_foreign_field_in_expression(right, current, owners)),
        Expression::Index { target, index } =>
            train_foreign_field_in_expression(target, current, owners)
                .or_else(|| train_foreign_field_in_expression(index, current, owners)),
        Expression::Slice { target, start, end, step } =>
            train_foreign_field_in_expression(target, current, owners)
                .or_else(|| [start, end, step].into_iter().flatten()
                    .find_map(|part| train_foreign_field_in_expression(part, current, owners))),
        Expression::Call { args, .. } => args.iter().find_map(|arg| train_foreign_field_in_expression(arg, current, owners)),
        Expression::ListLiteral(elements) => elements.iter()
            .find_map(|element| train_foreign_field_in_expression(&element.value, current, owners)),
        Expression::Literal(_) | Expression::None | Expression::Input | Expression::NamedInput(_) | Expression::SecretInput => None,
    }
}

fn train_foreign_field_in_statement(statement: &Statement, current: &str, owners: &HashMap<&str, &str>) -> Option<String> {
    let mut expressions: Vec<&Expression> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let mut bodies: Vec<&[Statement]> = Vec::new();
    match statement {
        Statement::VariableDecl(decl) => expressions.push(&decl.initial_value),
        Statement::InferredDecl { initial_value, .. } => expressions.push(initial_value),
        Statement::VTimeDecl(decl) => expressions.push(&decl.initial_value),
        Statement::ListDecl(decl) => expressions.extend(decl.elements.iter().map(|element| &element.value)),
        Statement::DictDecl(decl) => {
            for entry in &decl.entries {
                expressions.push(&entry.value);
                expressions.extend(entry.reserves.iter());
            }
        }
        Statement::Assignment(assignment) => { names.push(&assignment.name); expressions.push(&assignment.value); }
        Statement::SetDictElement { dict_name, key, value } => { names.push(dict_name); expressions.extend([key, value]); }
        Statement::AddToList { list_name, element } => { names.push(list_name); expressions.push(&element.value); }
        Statement::SetListElement { list_name, index, element } => {
            names.push(list_name); expressions.extend([index, &element.value]);
        }
        Statement::InfoAssignment(info) => names.extend([info.type_target.as_str(), info.protection_target.as_str(), info.source.as_str()]),
        Statement::SecretUp(name) => names.push(name),
        Statement::Expression(expr) | Statement::Out(expr) | Statement::Fail(expr) | Statement::Return(expr) => expressions.push(expr),
        Statement::Stop(expr) => expressions.extend(expr.iter()),
        Statement::ErrorReturn { message, code } => expressions.extend([message, code]),
        Statement::If(branches) => {
            expressions.push(&branches.condition);
            bodies.push(&branches.body);
            for branch in &branches.else_if_branches {
                expressions.push(&branch.condition);
                bodies.push(&branch.body);
            }
            bodies.extend(branches.else_body.as_deref());
        }
        Statement::While(loop_body) => {
            expressions.extend([&loop_body.condition, &loop_body.limit]);
            bodies.push(&loop_body.body);
            bodies.extend(loop_body.limit_body.as_deref());
            bodies.extend(loop_body.else_body.as_deref());
        }
        Statement::Match(branches) => {
            expressions.push(&branches.value);
            for case in &branches.cases {
                for pattern in &case.patterns {
                    match pattern {
                        apl_core::MatchPattern::Value(value) => expressions.push(value),
                        apl_core::MatchPattern::InclusiveRange { start, end } => expressions.extend([start, end]),
                    }
                }
                bodies.push(&case.body);
            }
            bodies.extend(branches.default_body.as_deref());
        }
        Statement::Pick(pick) => { expressions.push(&pick.value); bodies.push(&pick.body); }
        Statement::Go { guard, .. } => expressions.extend(guard.iter()),
        _ => {}
    }
    names.into_iter().find_map(|name| train_foreign_field_name(name, current, owners))
        .or_else(|| expressions.into_iter().find_map(|expr| train_foreign_field_in_expression(expr, current, owners)))
        .or_else(|| bodies.into_iter().flat_map(|body| body.iter())
            .find_map(|step| train_foreign_field_in_statement(step, current, owners)))
}

fn train_read_only_write(statement: &Statement, read_only: &BTreeSet<&str>) -> Option<String> {
    let written = match statement {
        Statement::Assignment(assignment) => Some(assignment.name.as_str()),
        Statement::AddToList { list_name, .. } | Statement::SetListElement { list_name, .. } => Some(list_name.as_str()),
        Statement::SetDictElement { dict_name, .. } => Some(dict_name.as_str()),
        Statement::SecretUp(name) => Some(name.as_str()),
        _ => None,
    };
    if let Some(name) = written.filter(|name| read_only.contains(name)) {
        return Some(name.to_owned());
    }
    let expressions: Vec<&Expression> = match statement {
        Statement::VariableDecl(decl) => vec![&decl.initial_value],
        Statement::InferredDecl { initial_value, .. } => vec![initial_value],
        Statement::VTimeDecl(decl) => vec![&decl.initial_value],
        Statement::ListDecl(decl) => decl.elements.iter().map(|item| &item.value).collect(),
        Statement::DictDecl(decl) => {
            let mut expressions = Vec::new();
            for entry in &decl.entries {
                expressions.push(&entry.value);
                expressions.extend(entry.reserves.iter());
            }
            expressions
        }
        Statement::Assignment(assignment) => vec![&assignment.value],
        Statement::SetDictElement { key, value, .. } => vec![key, value],
        Statement::AddToList { element, .. } => vec![&element.value],
        Statement::SetListElement { index, element, .. } => vec![index, &element.value],
        Statement::Expression(expr) | Statement::Out(expr) | Statement::Fail(expr) | Statement::Return(expr) => vec![expr],
        Statement::Stop(expr) => expr.iter().collect(),
        Statement::ErrorReturn { message, code } => vec![message, code],
        Statement::If(branches) => std::iter::once(&branches.condition)
            .chain(branches.else_if_branches.iter().map(|branch| &branch.condition)).collect(),
        Statement::While(loop_body) => vec![&loop_body.condition, &loop_body.limit],
        Statement::Match(branches) => {
            let mut expressions = vec![&branches.value];
            for case in &branches.cases {
                for pattern in &case.patterns {
                    match pattern {
                        apl_core::MatchPattern::Value(value) => expressions.push(value),
                        apl_core::MatchPattern::InclusiveRange { start, end } => expressions.extend([start, end]),
                    }
                }
            }
            expressions
        }
        Statement::Pick(pick) => vec![&pick.value],
        _ => Vec::new(),
    };
    if let Some(name) = expressions.into_iter().find_map(|expr| train_read_only_call(expr, read_only)) {
        return Some(name);
    }
    let nested: Vec<&[Statement]> = match statement {
        Statement::If(branches) => {
            let mut bodies = vec![branches.body.as_slice()];
            bodies.extend(branches.else_if_branches.iter().map(|branch| branch.body.as_slice()));
            bodies.extend(branches.else_body.as_deref());
            bodies
        }
        Statement::While(loop_body) => {
            let mut bodies = vec![loop_body.body.as_slice()];
            bodies.extend(loop_body.limit_body.as_deref());
            bodies.extend(loop_body.else_body.as_deref());
            bodies
        }
        Statement::Match(branches) => {
            let mut bodies: Vec<_> = branches.cases.iter().map(|case| case.body.as_slice()).collect();
            bodies.extend(branches.default_body.as_deref());
            bodies
        }
        Statement::Pick(pick) => vec![pick.body.as_slice()],
        _ => Vec::new(),
    };
    nested.into_iter().flat_map(|body| body.iter())
        .find_map(|statement| train_read_only_write(statement, read_only))
}

fn train_read_only_call(expression: &Expression, read_only: &BTreeSet<&str>) -> Option<String> {
    match expression {
        Expression::Call { name, args, .. } => {
            let mutating_positions: &[usize] = match name.as_str() {
                "std::add" | "std::set" | "std::pop" | "std::del"
                | "std::keypl" | "std::reserve" | "std::lock" | "std::unlock"
                | "threads::clear" | "threads::copy" => &[0],
                "threads::take" | "threads::put" | "threads::snapshot" => &[0, 1],
                "threads::recover" => &[2],
                _ => &[],
            };
            mutating_positions.iter().filter_map(|index| args.get(*index)).find_map(|arg| {
                let Expression::Variable(name) = arg else { return None };
                read_only.contains(name.as_str()).then(|| name.clone())
            }).or_else(|| args.iter().find_map(|arg| train_read_only_call(arg, read_only)))
        }
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. } | Expression::Unpack(inner) =>
            train_read_only_call(inner, read_only),
        Expression::Binary { left, right, .. } => train_read_only_call(left, read_only)
            .or_else(|| train_read_only_call(right, read_only)),
        Expression::Index { target, index } => train_read_only_call(target, read_only)
            .or_else(|| train_read_only_call(index, read_only)),
        Expression::Slice { target, start, end, step } => train_read_only_call(target, read_only)
            .or_else(|| [start, end, step].into_iter().flatten()
                .find_map(|part| train_read_only_call(part, read_only))),
        Expression::ListLiteral(elements) => elements.iter()
            .find_map(|item| train_read_only_call(&item.value, read_only)),
        _ => None,
    }
}

fn train_guard_reads_any(expression: &Expression, names: &BTreeSet<&str>) -> bool {
    match expression {
        Expression::Variable(name) | Expression::SelfCheck(name) => names.contains(name.as_str()),
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. } => train_guard_reads_any(inner, names),
        Expression::Binary { left, right, .. } => train_guard_reads_any(left, names) || train_guard_reads_any(right, names),
        Expression::Index { target, index } => train_guard_reads_any(target, names) || train_guard_reads_any(index, names),
        Expression::Slice { target, start, end, step } => {
            train_guard_reads_any(target, names)
                || [start, end, step].into_iter().flatten().any(|part| train_guard_reads_any(part, names))
        }
        Expression::ListLiteral(elements) => elements.iter().any(|element| train_guard_reads_any(&element.value, names)),
        Expression::Call { args, .. } => args.iter().any(|arg| train_guard_reads_any(arg, names)),
        _ => false,
    }
}

fn train_decl_name(statement: &Statement) -> Option<&str> {
    match statement {
        Statement::VariableDecl(decl) => Some(&decl.name),
        Statement::InferredDecl { name, .. } => Some(name),
        Statement::ListDecl(decl) => Some(&decl.name),
        Statement::DictDecl(decl) => Some(&decl.name),
        _ => None,
    }
}

fn train_guard_names_allowed(expression: &Expression, allowed: &BTreeSet<&str>) -> bool {
    match expression {
        Expression::Literal(_) | Expression::None => true,
        Expression::Variable(name) | Expression::SelfCheck(name) => allowed.contains(name.as_str()),
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. } => train_guard_names_allowed(inner, allowed),
        Expression::Binary { left, right, .. } => train_guard_names_allowed(left, allowed) && train_guard_names_allowed(right, allowed),
        Expression::Index { target, index } => train_guard_names_allowed(target, allowed) && train_guard_names_allowed(index, allowed),
        Expression::Slice { target, start, end, step } => {
            train_guard_names_allowed(target, allowed)
                && [start, end, step].into_iter().flatten().all(|part| train_guard_names_allowed(part, allowed))
        }
        Expression::ListLiteral(elements) => elements.iter().all(|element| train_guard_names_allowed(&element.value, allowed)),
        Expression::Input | Expression::NamedInput(_) | Expression::SecretInput | Expression::Call { .. } | Expression::Unpack(_) => false,
    }
}

fn train_guard_is_pure(expression: &Expression) -> bool {
    match expression {
        Expression::Literal(_) | Expression::None | Expression::Variable(_) | Expression::SelfCheck(_) => true,
        Expression::Grouped(inner) | Expression::Unary { expression: inner, .. } => train_guard_is_pure(inner),
        Expression::Binary { left, right, .. } => train_guard_is_pure(left) && train_guard_is_pure(right),
        Expression::Index { target, index } => train_guard_is_pure(target) && train_guard_is_pure(index),
        Expression::Slice { target, start, end, step } => {
            train_guard_is_pure(target)
                && [start, end, step].into_iter().flatten().all(|part| train_guard_is_pure(part))
        }
        Expression::ListLiteral(elements) => elements.iter().all(|element| train_guard_is_pure(&element.value)),
        Expression::Input | Expression::NamedInput(_) | Expression::SecretInput | Expression::Call { .. } | Expression::Unpack(_) => false,
    }
}

impl CompiledTrainPlan {
    fn shared_program(&self) -> Arc<CompiledProgram> {
        Arc::new(CompiledProgram {
            entry: self.fields,
            functions: self.functions.clone(),
            blocks: self.blocks.clone(),
            code: self.code.clone(),
            source_locations: vec![None; self.code.len()],
        })
    }
}

fn train_block_frame(blocks: &[CompiledBlock], block_id: BlockId) -> BlockFrame {
    BlockFrame {
        block_id,
        pc: blocks[block_id].start,
        loop_iterations: HashMap::new(),
        loop_limits: HashMap::new(),
    }
}

fn execute_resumable_train(
    runtime: &mut Runtime<'_, '_>,
    frames: &mut Vec<TrainFrame>,
    station: &mut TrainStationStorage,
) -> Result<TrainProgress, RuntimeError> {
    let result = execute_train_at_station(runtime, station, |runtime| {
        loop {
            let next = {
                let frame = frames.last_mut().ok_or_else(|| RuntimeError::Message("train lost its continuation".to_owned()))?;
                runtime.next_statement_op(&mut frame.block)?
            };
            let Some((_, op)) = next else {
                if matches!(frames.last().unwrap().kind, TrainFrameKind::Pick { .. }) {
                    if train_advance_pick(runtime, frames.last_mut().unwrap()) { continue; }
                }
                let frame = frames.pop().expect("active train has a frame");
                match frame.kind {
                    TrainFrameKind::Root => return Ok(TrainProgress::Finish),
                    TrainFrameKind::Scoped | TrainFrameKind::Loop { .. } => { runtime.scopes.pop(); }
                    TrainFrameKind::Pick { .. } => {}
                }
                continue;
            };
            match op {
                StatementOp::TrainGo { destination, guard } => return Ok(TrainProgress::Move(destination, guard)),
                StatementOp::ExecScopedBlock(body) => {
                    let block = runtime.program.as_ref().expect("train has program").blocks.as_slice();
                    frames.push(TrainFrame { block: train_block_frame(block, body), kind: TrainFrameKind::Scoped });
                    runtime.scopes.push(HashMap::new());
                }
                StatementOp::ExecLoopBody { body, continue_pc, break_pc } => {
                    let block = runtime.program.as_ref().expect("train has program").blocks.as_slice();
                    frames.push(TrainFrame {
                        block: train_block_frame(block, body),
                        kind: TrainFrameKind::Loop { continue_pc, break_pc },
                    });
                    runtime.scopes.push(HashMap::new());
                }
                StatementOp::Pick { value, item_name, body } => {
                    let value = runtime.eval_expression(&value)?;
                    let items = runtime.pick_items(value)?;
                    if !items.is_empty() {
                        let block = runtime.program.as_ref().expect("train has program").blocks.as_slice();
                        frames.push(TrainFrame {
                            block: train_block_frame(block, body),
                            kind: TrainFrameKind::Pick { items, next: 1, item_name: item_name.clone(), body },
                        });
                        runtime.scopes.push(HashMap::new());
                        let item = match &frames.last().unwrap().kind {
                            TrainFrameKind::Pick { items, .. } => items[0].clone(),
                            _ => unreachable!(),
                        };
                        runtime.declare_vtime(item_name, item);
                    }
                }
                StatementOp::Match { value, cases, default_body } => {
                    if let Some(body) = runtime.select_match_body(&value, &cases, default_body)? {
                        let block = runtime.program.as_ref().expect("train has program").blocks.as_slice();
                        frames.push(TrainFrame { block: train_block_frame(block, body), kind: TrainFrameKind::Scoped });
                        runtime.scopes.push(HashMap::new());
                    }
                }
                op => {
                    let flow = runtime.exec_statement_op(&mut frames.last_mut().unwrap().block, &op)?;
                    match flow {
                        Flow::None => {
                            if let Some(target) = runtime.train_join.take() {
                                return Ok(TrainProgress::Join(target));
                            }
                            if let Some((target, source, destination)) = runtime.train_recover.take() {
                                return Ok(TrainProgress::Recover(target, source, destination));
                            }
                        }
                        Flow::Stop => return Ok(TrainProgress::Finish),
                        Flow::Return(_) => return Err(RuntimeError::Message("thread body cannot return a value".to_owned())),
                        Flow::Break | Flow::Continue => {
                            let is_break = matches!(flow, Flow::Break);
                            loop {
                                let frame = frames.pop().ok_or_else(|| RuntimeError::Message("break/continue outside loop".to_owned()))?;
                                match frame.kind {
                                    TrainFrameKind::Root => return Err(RuntimeError::Message("break/continue outside loop".to_owned())),
                                    TrainFrameKind::Scoped => { runtime.scopes.pop(); }
                                    TrainFrameKind::Loop { continue_pc, break_pc } => {
                                        runtime.scopes.pop();
                                        let parent = &mut frames.last_mut().expect("loop has parent").block;
                                        if is_break {
                                            parent.loop_iterations.remove(&continue_pc);
                                            parent.loop_limits.remove(&continue_pc);
                                            parent.pc = break_pc;
                                        } else {
                                            parent.pc = continue_pc;
                                        }
                                        break;
                                    }
                                    TrainFrameKind::Pick { .. } => {
                                        if is_break {
                                            runtime.scopes.pop();
                                        } else {
                                            frames.push(frame);
                                            if train_advance_pick(runtime, frames.last_mut().unwrap()) { break; }
                                            frames.pop();
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    train_validate_no_station_views(runtime, station, Some(frames))?;
    result
}

fn train_advance_pick(runtime: &mut Runtime<'_, '_>, frame: &mut TrainFrame) -> bool {
    let TrainFrameKind::Pick { items, next, item_name, body } = &mut frame.kind else { unreachable!() };
    runtime.scopes.pop();
    if *next >= items.len() { return false; }
    let block = runtime.program.as_ref().expect("train has program").blocks.as_slice();
    frame.block = train_block_frame(block, *body);
    runtime.scopes.push(HashMap::new());
    runtime.declare_vtime(item_name.clone(), items[*next].clone());
    *next += 1;
    true
}

fn execute_train_segment(
    runtime: &mut Runtime<'_, '_>,
    station: &mut TrainStationStorage,
    body: BlockId,
) -> Result<Flow, RuntimeError> {
    let result = execute_train_at_station(runtime, station, |runtime| runtime.exec_active_block(body));
    train_validate_no_station_views(runtime, station, None)?;
    result
}

fn execute_train_at_station<T>(
    runtime: &mut Runtime<'_, '_>,
    station: &mut TrainStationStorage,
    work: impl FnOnce(&mut Runtime<'_, '_>) -> Result<T, RuntimeError>,
) -> Result<T, RuntimeError> {
    for name in station.absolute.keys().chain(station.lists.keys()) {
        if runtime.absolute.contains_key(name) || runtime.lists.contains_key(name) {
            return Err(RuntimeError::Message(format!(
                "train variable `{name}` conflicts with a station field"
            )));
        }
    }
    let absolute_names: Vec<_> = station.absolute.keys().cloned().collect();
    let list_names: Vec<_> = station.lists.keys().cloned().collect();
    let read_only_absolute: Vec<_> = station.read_only.iter()
        .filter_map(|name| station.absolute.get(name).map(|value| (name.clone(), value.clone()))).collect();
    let read_only_lists: Vec<_> = station.read_only.iter()
        .filter_map(|name| station.lists.get(name).map(|value| (name.clone(), value.clone()))).collect();
    runtime.absolute.extend(std::mem::take(&mut station.absolute));
    runtime.lists.extend(std::mem::take(&mut station.lists));
    runtime.train_context = Some(TrainExecutionContext {
        station_fields: absolute_names.iter().chain(list_names.iter()).cloned().collect(),
        read_only: station.read_only.clone(),
    });
    let result = work(runtime);
    runtime.train_context = None;
    for name in absolute_names {
        station.absolute.insert(name.clone(), runtime.absolute.remove(&name).expect("station field remains declared"));
    }
    for name in list_names {
        station.lists.insert(name.clone(), runtime.lists.remove(&name).expect("station list remains declared"));
    }
    let mut modified_read_only = None;
    for (name, previous) in read_only_absolute {
        if !station.absolute.get(&name).is_some_and(|current| {
            current.kind == previous.kind
                && current.value_type == previous.value_type
                && train_value_unchanged(&current.current, &previous.current)
        }) {
            station.absolute.insert(name.clone(), previous);
            modified_read_only.get_or_insert(name);
        }
    }
    for (name, previous) in read_only_lists {
        if !station.lists.get(&name).is_some_and(|current| train_value_unchanged(current, &previous)) {
            station.lists.insert(name.clone(), previous);
            modified_read_only.get_or_insert(name);
        }
    }
    if let Some(name) = modified_read_only {
        return Err(RuntimeError::Message(format!("station field `{name}` is read-only")));
    }
    result
}

fn train_value_unchanged(current: &RuntimeValue, previous: &RuntimeValue) -> bool {
    if current.protection != previous.protection {
        return false;
    }
    match (&current.data, &previous.data) {
        (RuntimeData::Float(left), RuntimeData::Float(right)) => left.to_bits() == right.to_bits(),
        (RuntimeData::List(left), RuntimeData::List(right)) => Arc::ptr_eq(left, right),
        (RuntimeData::Dict(left), RuntimeData::Dict(right)) => Arc::ptr_eq(left, right),
        (RuntimeData::Str(left), RuntimeData::Str(right)) => Arc::ptr_eq(left, right),
        _ => current.data == previous.data,
    }
}

fn train_collect_composite_ids(value: &RuntimeValue, ids: &mut HashSet<TrainCompositeId>) {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match &value.data {
            RuntimeData::List(items) => {
                if ids.insert(TrainCompositeId::List(Arc::as_ptr(items) as usize)) {
                    pending.extend(items.iter());
                }
            }
            RuntimeData::Dict(dictionary) => {
                if ids.insert(TrainCompositeId::Dict(Arc::as_ptr(dictionary) as usize)) {
                    for entry in dictionary.entries.values() {
                        pending.extend(entry.values.iter());
                    }
                }
            }
            _ => {}
        }
    }
}

fn train_value_has_composite_id(value: &RuntimeValue, ids: &HashSet<TrainCompositeId>) -> bool {
    let mut pending = vec![value];
    let mut visited = HashSet::new();
    while let Some(value) = pending.pop() {
        match &value.data {
            RuntimeData::List(items) => {
                let id = TrainCompositeId::List(Arc::as_ptr(items) as usize);
                if ids.contains(&id) { return true; }
                if visited.insert(id) { pending.extend(items.iter()); }
            }
            RuntimeData::Dict(dictionary) => {
                let id = TrainCompositeId::Dict(Arc::as_ptr(dictionary) as usize);
                if ids.contains(&id) { return true; }
                if visited.insert(id) {
                    for entry in dictionary.entries.values() {
                        pending.extend(entry.values.iter());
                    }
                }
            }
            _ => {}
        }
    }
    false
}

fn train_validate_no_station_views(
    runtime: &mut Runtime<'_, '_>,
    station: &TrainStationStorage,
    frames: Option<&[TrainFrame]>,
) -> Result<(), RuntimeError> {
    let composite = |value: &RuntimeValue| matches!(value.data, RuntimeData::List(_) | RuntimeData::Dict(_));
    let has_candidate = runtime.absolute.values().any(|slot| composite(&slot.current))
        || runtime.lists.values().any(composite)
        || runtime.scopes.iter().flat_map(|scope| scope.values()).any(composite)
        || frames.into_iter().flat_map(|frames| frames.iter()).any(|frame| {
            matches!(&frame.kind, TrainFrameKind::Pick { items, .. } if items.iter().any(composite))
        });
    if !has_candidate { return Ok(()); }
    let mut station_ids = HashSet::new();
    for slot in station.absolute.values() {
        train_collect_composite_ids(&slot.current, &mut station_ids);
    }
    for value in station.lists.values() {
        train_collect_composite_ids(value, &mut station_ids);
    }
    if station_ids.is_empty() { return Ok(()); }
    let private_has_view = runtime.absolute.values()
        .any(|slot| train_value_has_composite_id(&slot.current, &station_ids))
        || runtime.lists.values().any(|value| train_value_has_composite_id(value, &station_ids));
    let local_has_view = runtime.scopes.iter().flat_map(|scope| scope.values())
        .any(|value| train_value_has_composite_id(value, &station_ids));
    let frame_has_view = frames.into_iter().flat_map(|frames| frames.iter()).any(|frame| {
        if let TrainFrameKind::Pick { items, .. } = &frame.kind {
            items.iter().any(|value| train_value_has_composite_id(value, &station_ids))
        } else {
            false
        }
    });
    if private_has_view || local_has_view || frame_has_view {
        runtime.tainted_station_ids.extend(station_ids);
        return Err(RuntimeError::Message(
            "station-owned view cannot survive station departure; use threads::take for List ownership".to_owned()
        ));
    }
    Ok(())
}

pub fn compile_program_with_locations(
    program: &Program,
    locations: &[DebugSourceLocation],
) -> Result<CompiledProgram, RuntimeError> {
    let mut compiler = StatementCompiler::new(locations);
    let mut functions = HashMap::new();
    let mut entry_statements = Vec::new();
    let mut has_main = false;

    for (index, statement) in program.statements.iter().enumerate() {
        let path = vec![index];
        if let Statement::FunctionDecl(function) = statement {
            has_main |= function.name == "std::main";
            if functions
                .insert(
                    function.name.clone(),
                    compiler.compile_function(function, &path)?,
                )
                .is_some()
            {
                return Err(RuntimeError::Message(format!(
                    "duplicate function `{}`",
                    function.name
                )));
            }
        } else {
            entry_statements.push((statement, Some(path)));
        }
    }

    let main_entry = has_main.then(|| {
        Statement::Expression(Expression::Call {
            name: "std::main".to_owned(),
            args: Vec::new(),
            arg_names: Vec::new(),
        })
    });
    if let Some(main_entry) = &main_entry {
        entry_statements.push((main_entry, None));
    }

    let entry = compiler.compile_mapped_block(&entry_statements)?;
    Ok(CompiledProgram {
        entry,
        functions,
        blocks: compiler.blocks,
        code: compiler.code,
        source_locations: compiler.compiled_locations,
    })
}

struct StatementCompiler {
    blocks: Vec<CompiledBlock>,
    code: Vec<StatementOp>,
    source_locations: HashMap<Vec<usize>, DebugSourceLocation>,
    compiled_locations: Vec<Option<DebugSourceLocation>>,
    allow_train_go: bool,
}

impl StatementCompiler {
    fn new(locations: &[DebugSourceLocation]) -> Self {
        Self {
            blocks: Vec::new(),
            code: Vec::new(),
            source_locations: locations
                .iter()
                .cloned()
                .map(|location| (location.path.clone(), location))
                .collect(),
            compiled_locations: Vec::new(),
            allow_train_go: false,
        }
    }

    fn compile_function(
        &mut self,
        function: &FunctionDecl,
        path: &[usize],
    ) -> Result<CompiledFunction, RuntimeError> {
        let body_path = if self.source_locations.is_empty() {
            Vec::new()
        } else {
            nested_path(Some(path), 0)
        };
        Ok(CompiledFunction {
            params: function.params.clone(),
            param_contracts: function.param_contracts.clone(),
            return_contract: function.return_contract,
            body: self.compile_block(&function.body, &body_path)?,
        })
    }

    fn compile_block(
        &mut self,
        statements: &[Statement],
        base_path: &[usize],
    ) -> Result<BlockId, RuntimeError> {
        if self.source_locations.is_empty() {
            let mut ops = Vec::new();
            for statement in statements {
                ops.extend(self.compile_statement(statement, ops.len(), None)?);
            }
            let locations = vec![None; ops.len()];
            return self.finish_block(ops, locations);
        }
        let mapped = statements
            .iter()
            .enumerate()
            .map(|(index, statement)| {
                let mut path = base_path.to_vec();
                path.push(index);
                (statement, Some(path))
            })
            .collect::<Vec<_>>();
        self.compile_mapped_block(&mapped)
    }

    fn compile_mapped_block(
        &mut self,
        statements: &[(&Statement, Option<Vec<usize>>)],
    ) -> Result<BlockId, RuntimeError> {
        if self.source_locations.is_empty() {
            let mut ops = Vec::new();
            for &(statement, _) in statements {
                ops.extend(self.compile_statement(statement, ops.len(), None)?);
            }
            let locations = vec![None; ops.len()];
            return self.finish_block(ops, locations);
        }
        let mut ops = Vec::new();
        let mut locations = Vec::new();
        for &(statement, ref path) in statements {
            let statement_ops = self.compile_statement(statement, ops.len(), path.as_deref())?;
            let location = path
                .as_ref()
                .and_then(|path| self.source_locations.get(path))
                .cloned();
            locations.extend(
                statement_ops
                    .iter()
                    .enumerate()
                    .map(|(index, _)| (index == 0).then(|| location.clone()).flatten()),
            );
            ops.extend(statement_ops);
        }
        self.finish_block(ops, locations)
    }

    fn finish_block(
        &mut self,
        mut ops: Vec<StatementOp>,
        locations: Vec<Option<DebugSourceLocation>>,
    ) -> Result<BlockId, RuntimeError> {
        let start = self.code.len();
        for op in &mut ops {
            absolutize_statement_op_pcs(op, start);
        }
        let end = start + ops.len();
        let id = self.blocks.len();
        self.code.extend(ops);
        self.compiled_locations.extend(locations);
        self.blocks.push(CompiledBlock { start, end });
        Ok(id)
    }

    fn compile_statement(
        &mut self,
        statement: &Statement,
        base_pc: usize,
        path: Option<&[usize]>,
    ) -> Result<Vec<StatementOp>, RuntimeError> {
        let op = match statement {
            Statement::Include(_)
            | Statement::Exclude { .. }
            | Statement::UsingNamespace(_)
            | Statement::NoConflicts(_) => return Ok(Vec::new()),
            Statement::VariableDecl(decl) => StatementOp::VariableDecl(CompiledVariableDecl {
                kind: decl.kind,
                value_type: decl.value_type,
                name: decl.name.clone(),
                initial_value: compile_expression(&decl.initial_value),
            }),
            Statement::InferredDecl { name, initial_value } => StatementOp::InferredDecl {
                name: name.clone(), initial_value: compile_expression(initial_value),
            },
            Statement::ListDecl(decl) => StatementOp::ListDecl(CompiledListDecl {
                name: decl.name.clone(),
                elements: decl.elements.iter().map(compile_list_element).collect(),
            }),
            Statement::DictDecl(decl) => StatementOp::DictDecl(CompiledDictDecl {
                name: decl.name.clone(),
                entries: decl.entries.iter().map(|entry| CompiledDictEntry {
                    key: entry.key.clone(), kind: entry.kind, value_type: entry.value_type,
                    value: compile_expression(&entry.value),
                    reserves: entry.reserves.iter().map(compile_expression).collect(),
                }).collect(),
            }),
            Statement::SetDictElement { dict_name, key, value } => StatementOp::SetDictElement {
                dict_name: dict_name.clone(), key: compile_expression(key), value: compile_expression(value),
            },
            Statement::VTimeDecl(decl) => StatementOp::VTimeDecl(CompiledVTimeDecl {
                name: decl.name.clone(),
                initial_value: compile_expression(&decl.initial_value),
            }),
            Statement::FunctionDecl(_) => return Ok(Vec::new()),
            Statement::DecoratorDecl { .. } | Statement::Decorated { .. } => {
                return Err(RuntimeError::Message("decorator declarations must be lowered before execution".to_owned()));
            }
            Statement::StationDecl(_) => return Err(RuntimeError::Message("station execution is not connected to the APL runtime yet".to_owned())),
            Statement::ThreadDecl(_) => return Err(RuntimeError::Message("thread execution is not connected to the APL runtime yet".to_owned())),
            Statement::SecretVisibleBlock { source, body }
            | Statement::SecretVisibleIntBlock { source, body, .. } => {
                let source_name = match source {
                    Expression::Variable(name) => name.clone(),
                    _ => return Err(RuntimeError::Message(
                        "secret red zone source must be a variable".to_owned(),
                    )),
                };
                let bounds = match statement {
                    Statement::SecretVisibleIntBlock { min, max, .. } => {
                        Some((compile_expression(min), compile_expression(max)))
                    }
                    _ => None,
                };
                StatementOp::SecretVisibleProjection {
                    source: compile_expression(source),
                    source_name,
                    value_type: if bounds.is_some() { ValueType::Int } else { ValueType::Bool },
                    bounds,
                    body: self.compile_nested_block(body, path, 0)?,
                }
            }
            Statement::Go { destination, guard } if self.allow_train_go => StatementOp::TrainGo {
                destination: destination.clone(), guard: guard.as_ref().map(compile_expression),
            },
            Statement::Go { .. } => return Err(RuntimeError::Message("nested go requires stackless control-flow lowering".to_owned())),
            Statement::Assignment(assignment) if assignment.name == "VISIBLE"
                && assignment.operator == AssignmentOperator::Assign =>
            {
                StatementOp::SetVisibleValue(compile_expression(&assignment.value))
            }
            Statement::Assignment(assignment) => StatementOp::Assignment(CompiledAssignment {
                name: assignment.name.clone(),
                operator: assignment.operator,
                value: compile_expression(&assignment.value),
            }),
            Statement::InfoAssignment(assignment) => {
                StatementOp::InfoAssignment(assignment.clone())
            }
            Statement::AddToList { list_name, element } => StatementOp::AddToList {
                list_name: list_name.clone(),
                element: compile_list_element(element),
            },
            Statement::SetListElement {
                list_name,
                index,
                element,
            } => StatementOp::SetListElement {
                list_name: list_name.clone(),
                index: compile_expression(index),
                element: compile_list_element(element),
            },
            Statement::Expression(expression) => {
                StatementOp::Expression(compile_expression(expression))
            }
            Statement::SecretUp(name) => StatementOp::SecretUp(name.clone()),
            Statement::Out(expression) => StatementOp::Out(compile_expression(expression)),
            Statement::Stop(reason) => StatementOp::Stop(reason.as_ref().map(compile_expression)),
            Statement::Fail(reason) => StatementOp::Fail(compile_expression(reason)),
            Statement::ErrorReturn { message, code } => StatementOp::ErrorReturn {
                message: compile_expression(message),
                code: compile_expression(code),
            },
            Statement::Return(expression) => StatementOp::Return(compile_expression(expression)),
            Statement::If(if_statement) => {
                return self.compile_if_statement(if_statement, base_pc, path);
            }
            Statement::TimedIf(if_statement) => {
                return self.compile_timed_if_statement(if_statement, path);
            }
            Statement::While(while_statement) => {
                let mut ops = vec![
                    StatementOp::LoopCheck {
                        condition: compile_expression(&while_statement.condition),
                        limit: compile_expression(&while_statement.limit),
                        normal_exit_pc: 0,
                        limit_exit_pc: 0,
                        else_exit_pc: 0,
                    },
                    StatementOp::ExecLoopBody {
                        body: self.compile_nested_block(&while_statement.body, path, 0)?,
                        continue_pc: base_pc,
                        break_pc: 0,
                    },
                    StatementOp::Jump { target_pc: base_pc },
                ];
                let mut limit_jump_index = None;
                let limit_exit_pc = if let Some(body) = &while_statement.limit_body {
                    let pc = base_pc + ops.len();
                    ops.push(StatementOp::ExecScopedBlock(
                        self.compile_nested_block(body, path, 1)?,
                    ));
                    limit_jump_index = Some(ops.len());
                    ops.push(StatementOp::Jump { target_pc: 0 });
                    pc
                } else {
                    0
                };
                let else_exit_pc = if let Some(body) = &while_statement.else_body {
                    let pc = base_pc + ops.len();
                    ops.push(StatementOp::ExecScopedBlock(
                        self.compile_nested_block(body, path, 2)?,
                    ));
                    pc
                } else {
                    0
                };
                let end_pc = base_pc + ops.len();
                if let StatementOp::LoopCheck {
                    normal_exit_pc,
                    limit_exit_pc: target_limit,
                    else_exit_pc: target_else,
                    ..
                } = &mut ops[0]
                {
                    *normal_exit_pc = end_pc;
                    *target_limit = if limit_exit_pc == 0 {
                        end_pc
                    } else {
                        limit_exit_pc
                    };
                    *target_else = if else_exit_pc == 0 {
                        end_pc
                    } else {
                        else_exit_pc
                    };
                }
                if let StatementOp::ExecLoopBody { break_pc, .. } = &mut ops[1] {
                    *break_pc = end_pc;
                }
                if let Some(index) = limit_jump_index {
                    if let StatementOp::Jump { target_pc } = &mut ops[index] {
                        *target_pc = end_pc;
                    }
                }
                return Ok(ops);
            }
            Statement::Match(match_statement) => {
                let mut cases = Vec::with_capacity(match_statement.cases.len());
                for (index, case) in match_statement.cases.iter().enumerate() {
                    let patterns = case
                        .patterns
                        .iter()
                        .map(|pattern| match pattern {
                            apl_core::MatchPattern::Value(value) => {
                                CompiledMatchPattern::Value(compile_expression(value))
                            }
                            apl_core::MatchPattern::InclusiveRange { start, end } => {
                                CompiledMatchPattern::InclusiveRange {
                                    start: compile_expression(start),
                                    end: compile_expression(end),
                                }
                            }
                        })
                        .collect();
                    cases.push((
                        patterns,
                        self.compile_nested_block(&case.body, path, index)?,
                    ));
                }
                let default_body = match_statement
                    .default_body
                    .as_deref()
                    .map(|body| self.compile_nested_block(body, path, match_statement.cases.len()))
                    .transpose()?;
                StatementOp::Match {
                    value: compile_expression(&match_statement.value),
                    cases,
                    default_body,
                }
            }
            Statement::Pick(pick_statement) => StatementOp::Pick {
                value: compile_expression(&pick_statement.value),
                item_name: pick_statement.item_name.clone(),
                body: self.compile_nested_block(&pick_statement.body, path, 0)?,
            },
            Statement::Break => StatementOp::Break,
            Statement::Continue => StatementOp::Continue,
        };
        Ok(vec![op])
    }

    fn compile_if_statement(
        &mut self,
        if_statement: &apl_core::IfStatement,
        base_pc: usize,
        path: Option<&[usize]>,
    ) -> Result<Vec<StatementOp>, RuntimeError> {
        let mut branches = Vec::new();
        branches.push((
            compile_expression(&if_statement.condition),
            self.compile_nested_block(&if_statement.body, path, 0)?,
        ));
        for (index, branch) in if_statement.else_if_branches.iter().enumerate() {
            branches.push((
                compile_expression(&branch.condition),
                self.compile_nested_block(&branch.body, path, index + 1)?,
            ));
        }
        let else_body = if_statement
            .else_body
            .as_deref()
            .map(|body| {
                self.compile_nested_block(body, path, if_statement.else_if_branches.len() + 1)
            })
            .transpose()?;

        let branch_count = branches.len();
        let local_end = branch_count * 3 + usize::from(else_body.is_some());
        let mut ops = Vec::new();
        for (index, (condition, body)) in branches.into_iter().enumerate() {
            let next_branch = (index + 1) * 3;
            let false_target = if index + 1 == branch_count {
                if else_body.is_some() {
                    local_end - 1
                } else {
                    local_end
                }
            } else {
                next_branch
            };
            ops.push(StatementOp::JumpIfFalse {
                condition,
                target_pc: base_pc + false_target,
            });
            ops.push(StatementOp::ExecScopedBlock(body));
            ops.push(StatementOp::Jump {
                target_pc: base_pc + local_end,
            });
        }
        if let Some(body) = else_body {
            ops.push(StatementOp::ExecScopedBlock(body));
        }
        Ok(ops)
    }

    fn compile_timed_if_statement(
        &mut self,
        if_statement: &apl_core::IfStatement,
        path: Option<&[usize]>,
    ) -> Result<Vec<StatementOp>, RuntimeError> {
        let Some(else_body) = if_statement.else_body.as_deref() else {
            return Err(RuntimeError::Message("TIMED_IF requires an else branch".to_owned()));
        };
        let mut branches = Vec::with_capacity(if_statement.else_if_branches.len() + 1);
        branches.push((
            compile_expression(&if_statement.condition),
            self.compile_nested_block(&if_statement.body, path, 0)?,
        ));
        for (index, branch) in if_statement.else_if_branches.iter().enumerate() {
            branches.push((
                compile_expression(&branch.condition),
                self.compile_nested_block(&branch.body, path, index + 1)?,
            ));
        }
        let else_block = self.compile_nested_block(
            else_body,
            path,
            if_statement.else_if_branches.len() + 1,
        )?;
        Ok(vec![StatementOp::TimedIf { branches, else_body: else_block }])
    }

    fn compile_nested_block(
        &mut self,
        statements: &[Statement],
        path: Option<&[usize]>,
        segment: usize,
    ) -> Result<BlockId, RuntimeError> {
        if self.source_locations.is_empty() {
            self.compile_block(statements, &[])
        } else {
            self.compile_block(statements, &nested_path(path, segment))
        }
    }
}

fn nested_path(path: Option<&[usize]>, segment: usize) -> Vec<usize> {
    let mut nested = path.unwrap_or_default().to_vec();
    nested.push(segment);
    nested
}

fn absolutize_statement_op_pcs(op: &mut StatementOp, block_start: usize) {
    match op {
        StatementOp::Jump { target_pc } | StatementOp::JumpIfFalse { target_pc, .. } => {
            *target_pc += block_start;
        }
        StatementOp::LoopCheck {
            normal_exit_pc,
            limit_exit_pc,
            else_exit_pc,
            ..
        } => {
            *normal_exit_pc += block_start;
            *limit_exit_pc += block_start;
            *else_exit_pc += block_start;
        }
        StatementOp::ExecLoopBody {
            continue_pc,
            break_pc,
            ..
        } => {
            *continue_pc += block_start;
            *break_pc += block_start;
        }
        _ => {}
    }
}

fn compile_list_element(element: &apl_core::ListElement) -> CompiledListElement {
    CompiledListElement {
        value: compile_expression(&element.value),
        protection: element.protection,
    }
}

fn compile_expression(expression: &Expression) -> CompiledExpression {
    let mut ops = Vec::new();
    compile_expression_ops(expression, &mut ops);
    CompiledExpression {
        ops,
        form: expression_form(expression),
    }
}

fn compile_expression_ops(expression: &Expression, ops: &mut Vec<ExpressionOp>) {
    match expression {
        Expression::Literal(value) => ops.push(ExpressionOp::PushLiteral(value.clone())),
        Expression::ListLiteral(elements) => {
            let protections = elements
                .iter()
                .map(|element| {
                    compile_expression_ops(&element.value, ops);
                    element.protection
                })
                .collect();
            ops.push(ExpressionOp::BuildList(protections));
        }
        Expression::None => ops.push(ExpressionOp::PushNone),
        Expression::Input => ops.push(ExpressionOp::ReadInput),
        Expression::NamedInput(name) => ops.push(ExpressionOp::ReadNamedInput(name.clone())),
        Expression::SecretInput => ops.push(ExpressionOp::ReadSecretInput),
        Expression::Variable(name) => ops.push(ExpressionOp::LoadVariable(name.clone())),
        Expression::Call { name, args, .. } => {
            for arg in args {
                compile_expression_ops(arg, ops);
            }
            ops.push(ExpressionOp::Call {
                name: runtime_call_name(name),
                arg_count: args.len(),
                arg_forms: args.iter().map(expression_form).collect(),
            });
        }
        Expression::Index { target, index } => {
            compile_expression_ops(target, ops);
            if let Expression::Variable(name) = index.as_ref() {
                ops.push(ExpressionOp::IndexNamed(name.clone()));
            } else {
                compile_expression_ops(index, ops);
                ops.push(ExpressionOp::Index);
            }
        }
        Expression::Slice {
            target,
            start,
            end,
            step,
        } => {
            compile_expression_ops(target, ops);
            if let Some(start) = start {
                compile_expression_ops(start, ops);
            }
            if let Some(end) = end {
                compile_expression_ops(end, ops);
            }
            if let Some(step) = step {
                compile_expression_ops(step, ops);
            }
            ops.push(ExpressionOp::Slice {
                has_start: start.is_some(),
                has_end: end.is_some(),
                has_step: step.is_some(),
            });
        }
        Expression::Unary {
            operator,
            expression,
        } => {
            compile_expression_ops(expression, ops);
            ops.push(ExpressionOp::Unary(*operator));
        }
        Expression::Binary {
            left,
            operator,
            right,
        } => {
            compile_expression_ops(left, ops);
            compile_expression_ops(right, ops);
            ops.push(ExpressionOp::Binary(*operator));
        }
        Expression::SelfCheck(name) => ops.push(ExpressionOp::SelfCheck(name.clone())),
        Expression::Grouped(inner) | Expression::Unpack(inner) => compile_expression_ops(inner, ops),
    }
}

fn runtime_call_name(name: &str) -> String {
    if name == "std::main" {
        name.to_owned()
    } else if let Some(symbol) = name.strip_prefix("std::") {
        symbol.to_owned()
    } else {
        name.replace("::", ".")
    }
}

fn expression_form(expression: &Expression) -> ExpressionForm {
    match expression {
        Expression::Input => ExpressionForm::Input,
        Expression::NamedInput(_) => ExpressionForm::Input,
        Expression::SecretInput => ExpressionForm::SecretInput,
        Expression::Variable(name) => ExpressionForm::Variable(name.clone()),
        Expression::Grouped(inner) | Expression::Unpack(inner) => expression_form(inner),
        _ => ExpressionForm::Other,
    }
}

pub fn compile_ir_bytes(bytes: &[u8]) -> Result<CompiledProgram, RuntimeError> {
    let program = apl_ir::decode_program(bytes)?;
    compile_program(&program)
}

pub fn run_compiled_program(
    program: &CompiledProgram,
    input: Vec<String>,
) -> Result<RunOutput, RuntimeError> {
    let mut runtime = Runtime::new(input);
    runtime.run(program)
}

pub fn run_compiled_program_shared(
    program: Arc<CompiledProgram>,
    input: Vec<String>,
) -> Result<RunOutput, RuntimeError> {
    let mut runtime = Runtime::new(input);
    runtime.run_shared(program)
}

pub fn run_compiled_program_with_arguments(
    program: &CompiledProgram,
    input: Vec<String>,
    arguments: &[String],
) -> Result<RunOutput, RuntimeError> {
    let arguments = parse_numbered_input_arguments(arguments)
        .map_err(|message| RuntimeError::Message(format!("input argument error: {message}")))?;
    run_compiled_program_with_numbered_arguments(program, input, arguments)
}

pub fn run_compiled_program_with_numbered_arguments(
    program: &CompiledProgram,
    input: Vec<String>,
    arguments: NumberedInputArguments,
) -> Result<RunOutput, RuntimeError> {
    let mut runtime = Runtime::new_with_arguments(input, arguments);
    runtime.run(program)
}

pub fn run_program_debug<F>(
    program: &Program,
    locations: &[DebugSourceLocation],
    input: Vec<String>,
    mut hook: F,
) -> Result<RunOutput, RuntimeError>
where
    F: FnMut(&DebugSnapshot) -> DebugAction + Send,
{
    let compiled = compile_program_with_locations(program, locations)?;
    let mut runtime = Runtime::new_debug(input, &mut hook);
    runtime.run(&compiled)
}

pub fn run_ir_bytes(bytes: &[u8], input: Vec<String>) -> Result<RunOutput, RuntimeError> {
    run_ir_bytes_with_arguments(bytes, input, &[])
}

pub fn run_ir_bytes_with_arguments(
    bytes: &[u8],
    input: Vec<String>,
    arguments: &[String],
) -> Result<RunOutput, RuntimeError> {
    match run_ir_bytes_report_with_arguments(bytes, input, arguments)? {
        IrRunReport::Ordinary(output) => Ok(output),
        IrRunReport::Threaded(report) => report.into_result(),
    }
}

pub fn run_ir_bytes_report_with_arguments(
    bytes: &[u8],
    input: Vec<String>,
    arguments: &[String],
) -> Result<IrRunReport, RuntimeError> {
    let arguments = parse_numbered_input_arguments(arguments)
        .map_err(|message| RuntimeError::Message(format!("input argument error: {message}")))?;
    run_ir_bytes_report_with_numbered_arguments(bytes, input, arguments)
}

pub fn run_ir_bytes_report_with_numbered_arguments(
    bytes: &[u8],
    input: Vec<String>,
    arguments: NumberedInputArguments,
) -> Result<IrRunReport, RuntimeError> {
    let source = apl_ir::decode_program(bytes)?;
    if source.statements.iter().any(|statement| matches!(statement, Statement::ThreadDecl(_))) {
        return run_thread_program_report_with_numbered_arguments(&source, input, arguments, 2)
            .map(IrRunReport::Threaded);
    }
    let program = compile_program(&source)?;
    run_compiled_program_with_numbered_arguments(&program, input, arguments).map(IrRunReport::Ordinary)
}

struct RuntimeInput {
    stdin: VecDeque<String>,
    arguments: BTreeMap<usize, String>,
    named_arguments: BTreeMap<String, String>,
    next_slot: usize,
}

impl RuntimeInput {
    fn new(stdin: Vec<String>, arguments: NumberedInputArguments) -> Self {
        Self {
            stdin: stdin.into(),
            arguments: arguments.values,
            named_arguments: arguments.named_values,
            next_slot: 1,
        }
    }

    fn read_named(&mut self, name: &str) -> Option<String> {
        self.named_arguments.remove(name)
    }

    fn read(&mut self) -> Result<(Option<String>, bool, usize), RuntimeError> {
        let slot = self.next_slot;
        self.next_slot = self
            .next_slot
            .checked_add(1)
            .ok_or_else(|| RuntimeError::Message("input slot counter overflow".to_owned()))?;
        if let Some(value) = self.arguments.remove(&slot) {
            return Ok((Some(value), true, slot));
        }
        Ok((self.stdin.pop_front(), false, slot))
    }
}

enum ProgramHandle<'a> {
    Borrowed(&'a CompiledProgram),
    Shared(Arc<CompiledProgram>),
}

impl std::ops::Deref for ProgramHandle<'_> {
    type Target = CompiledProgram;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Borrowed(program) => program,
            Self::Shared(program) => program,
        }
    }
}

struct Runtime<'a, 'debug> {
    program: Option<ProgramHandle<'a>>,
    absolute: HashMap<String, AbsoluteSlot>,
    lists: HashMap<String, RuntimeValue>,
    scopes: Vec<HashMap<String, RuntimeValue>>,
    input: RuntimeInput,
    stdout: String,
    stopped: bool,
    debug_hook: Option<&'debug mut (dyn FnMut(&DebugSnapshot) -> DebugAction + Send)>,
    call_stack: Vec<String>,
    decorator_runs: HashMap<i64, DecoratorStepRun>,
    next_decorator_run: i64,
    timer: TimerState,
    net: NetHost,
    raw_memory: RawMemoryTable,
    windows: WindowsHost,
    train_context: Option<TrainExecutionContext>,
    train_spawns: Vec<(String, i64)>,
    train_join: Option<i64>,
    train_joined_status: HashMap<i64, TrainState>,
    train_recover: Option<(i64, String, String)>,
    train_cancels: Vec<i64>,
    tainted_station_ids: HashSet<TrainCompositeId>,
    secret_visible_depth: usize,
    secret_visible_capture: Option<VisibleCapture>,
    secret_visible_type: Option<ValueType>,
    secret_visible_bounds: Option<(i64, i64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisibleCapture {
    Flag(bool),
    Int(i64),
}

#[derive(Debug, Clone, PartialEq)]
struct AbsoluteSlot {
    kind: VariableKind,
    value_type: ValueType,
    initial: RuntimeValue,
    current: RuntimeValue,
}

#[derive(Debug, Clone, PartialEq)]
struct RuntimeValue {
    data: RuntimeData,
    protection: ProtectionLevel,
    visible_flag: Option<bool>,
    visible_int: Option<i64>,
}

/// Host-owned TCP capabilities used by the experimental `net` module.
///
/// APL receives only monotonically increasing IDs. Native socket addresses and
/// OS objects never become runtime values, matching the raw-memory capability
/// boundary already used by the other system libraries.
#[derive(Default)]
struct NetHost {
    next_id: i64,
    sockets: HashMap<i64, NetSocket>,
}

enum NetSocket {
    Stream(TcpStream),
    #[cfg(windows)]
    TlsStream(TlsStream<TcpStream>),
    #[cfg(target_os = "linux")]
    TlsStream(StreamOwned<ClientConnection, TcpStream>),
    Listener(TcpListener),
    Datagram(UdpSocket),
}

#[cfg(target_os = "linux")]
fn linux_tls_stream(host: &str, stream: TcpStream) -> Result<StreamOwned<ClientConnection, TcpStream>, RuntimeError> {
    let mut stream = stream;
    let handshake_timeout = Duration::from_secs(10);
    stream
        .set_read_timeout(Some(handshake_timeout))
        .map_err(|error| RuntimeError::Message(format!("TLS handshake timeout setup failed: {error}")))?;
    stream
        .set_write_timeout(Some(handshake_timeout))
        .map_err(|error| RuntimeError::Message(format!("TLS handshake timeout setup failed: {error}")))?;
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.to_owned())
        .map_err(|_| RuntimeError::Message(format!("invalid TLS server name `{host}`")))?;
    let mut connection = ClientConnection::new(Arc::new(config), server_name)
        .map_err(|error| RuntimeError::Message(format!("TLS connector failed: {error}")))?;
    while connection.is_handshaking() {
        connection.complete_io(&mut stream).map_err(|error| {
            RuntimeError::Message(format!("TLS handshake failed: {error}"))
        })?;
    }
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    Ok(StreamOwned::new(connection, stream))
}

impl NetHost {
    fn new() -> Self {
        Self { next_id: 1, sockets: HashMap::new() }
    }

    fn insert(&mut self, socket: NetSocket) -> Result<i64, RuntimeError> {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1)
            .ok_or_else(|| RuntimeError::Message("net socket ID space exhausted".to_owned()))?;
        self.sockets.insert(id, socket);
        Ok(id)
    }

    fn remove(&mut self, id: i64) -> Option<NetSocket> {
        self.sockets.remove(&id)
    }

    fn listener(&self, id: i64) -> Result<&TcpListener, RuntimeError> {
        match self.sockets.get(&id) {
            Some(NetSocket::Listener(listener)) => Ok(listener),
            Some(NetSocket::Stream(_)) => Err(RuntimeError::Message(
                "net::accept requires a listener socket".to_owned(),
            )),
            #[cfg(windows)]
            Some(NetSocket::TlsStream(_)) => Err(RuntimeError::Message(
                "net::accept requires a listener socket".to_owned(),
            )),
            #[cfg(target_os = "linux")]
            Some(NetSocket::TlsStream(_)) => Err(RuntimeError::Message(
                "net::accept requires a listener socket".to_owned(),
            )),
            Some(NetSocket::Datagram(_)) => Err(RuntimeError::Message(
                "net::accept requires a listener socket".to_owned(),
            )),
            None => Err(RuntimeError::Message(format!("unknown net socket ID `{id}`"))),
        }
    }

    fn write_stream(&mut self, id: i64, payload: &[u8]) -> Result<usize, RuntimeError> {
        match self.sockets.get_mut(&id) {
            Some(NetSocket::Stream(stream)) => stream.write(payload).map_err(|error| RuntimeError::Message(error.to_string())),
            #[cfg(windows)]
            Some(NetSocket::TlsStream(stream)) => stream.write(payload).map_err(|error| RuntimeError::Message(error.to_string())),
            #[cfg(target_os = "linux")]
            Some(NetSocket::TlsStream(stream)) => stream.write(payload).map_err(|error| RuntimeError::Message(error.to_string())),
            Some(NetSocket::Listener(_)) => Err(RuntimeError::Message(
                "net operation requires a connection socket".to_owned(),
            )),
            Some(NetSocket::Datagram(_)) => Err(RuntimeError::Message(
                "net::send requires a connection socket; use net::udp_send_to for datagrams".to_owned(),
            )),
            None => Err(RuntimeError::Message(format!("unknown net socket ID `{id}`"))),
        }
    }

    fn read_stream(&mut self, id: i64, buffer: &mut [u8]) -> Result<usize, std::io::Error> {
        match self.sockets.get_mut(&id) {
            Some(NetSocket::Stream(stream)) => stream.read(buffer),
            #[cfg(windows)]
            Some(NetSocket::TlsStream(stream)) => stream.read(buffer),
            #[cfg(target_os = "linux")]
            Some(NetSocket::TlsStream(stream)) => stream.read(buffer),
            Some(NetSocket::Listener(_)) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "net operation requires a connection socket",
            )),
            Some(NetSocket::Datagram(_)) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "net::receive requires a connection socket; use net::udp_receive_from for datagrams",
            )),
            None => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "unknown net socket ID",
            )),
        }
    }

    fn set_timeout(&mut self, id: i64, timeout: Option<Duration>) -> Result<(), RuntimeError> {
        match self.sockets.get_mut(&id) {
            Some(NetSocket::Stream(stream)) => {
                stream.set_read_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
                stream.set_write_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
            }
            #[cfg(windows)]
            Some(NetSocket::TlsStream(stream)) => {
                stream.get_mut().set_read_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
                stream.get_mut().set_write_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
            }
            #[cfg(target_os = "linux")]
            Some(NetSocket::TlsStream(stream)) => {
                stream.get_mut().set_read_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
                stream.get_mut().set_write_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
            }
            Some(NetSocket::Listener(_)) => return Err(RuntimeError::Message(
                "net operation requires a connection socket".to_owned(),
            )),
            Some(NetSocket::Datagram(socket)) => {
                socket.set_nonblocking(timeout.is_none()).map_err(|error| RuntimeError::Message(error.to_string()))?;
                socket.set_read_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
                socket.set_write_timeout(timeout).map_err(|error| RuntimeError::Message(error.to_string()))?;
            }
            None => return Err(RuntimeError::Message(format!("unknown net socket ID `{id}`"))),
        }
        Ok(())
    }

    fn send_datagram(&mut self, id: i64, target: &str, port: u16, payload: &[u8]) -> Result<usize, RuntimeError> {
        let socket = match self.sockets.get_mut(&id) {
            Some(NetSocket::Datagram(socket)) => socket,
            Some(_) => return Err(RuntimeError::Message("net::udp_send_to requires a datagram socket".to_owned())),
            None => return Err(RuntimeError::Message(format!("unknown net socket ID `{id}`"))),
        };
        let Ok(addresses) = (target, port).to_socket_addrs() else {
            return Err(RuntimeError::Message("net::udp_send_to could not resolve target".to_owned()));
        };
        let Some(address) = addresses.into_iter().next() else {
            return Err(RuntimeError::Message("net::udp_send_to target has no addresses".to_owned()));
        };
        socket.send_to(payload, address).map_err(|error| RuntimeError::Message(error.to_string()))
    }

    fn receive_datagram(&mut self, id: i64, buffer: &mut [u8]) -> Result<(usize, SocketAddr), std::io::Error> {
        match self.sockets.get_mut(&id) {
            Some(NetSocket::Datagram(socket)) => socket.recv_from(buffer),
            Some(_) => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "net::udp_receive_from requires a datagram socket")),
            None => Err(std::io::Error::new(std::io::ErrorKind::NotFound, "unknown net socket ID")),
        }
    }
}

#[derive(Debug, PartialEq)]
struct RuntimeString {
    text: String,
    chars: Vec<char>,
}

impl RuntimeString {
    fn new(text: String) -> Self {
        let chars = text.chars().collect();
        Self { text, chars }
    }

    fn as_str(&self) -> &str {
        &self.text
    }
}

#[derive(Debug, Clone, PartialEq)]
enum RuntimeData {
    FromEnd(i64),
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Arc<RuntimeString>),
    Bytes(Vec<u8>),
    Json(String),
    List(Arc<Vec<RuntimeValue>>),
    Dict(Arc<RuntimeDictionary>),
    None,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct RuntimeDictionary {
    entries: HashMap<DictionaryKey, RuntimeDictionaryEntry>,
    depth: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum DictionaryKey {
    Text(String),
    Int(i64),
    Float(u64),
}

fn dictionary_key(value: &RuntimeValue) -> Result<DictionaryKey, RuntimeError> {
    match &value.data {
        RuntimeData::Str(text) => Ok(DictionaryKey::Text(text.as_str().to_owned())),
        RuntimeData::Int(value) => Ok(DictionaryKey::Int(*value)),
        RuntimeData::Float(value) if value.is_finite() => {
            Ok(DictionaryKey::Float(if *value == 0.0 { 0.0f64.to_bits() } else { value.to_bits() }))
        }
        _ => Err(RuntimeError::Message("dict key must be Str, Int, or finite Float".to_owned())),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct RuntimeDictionaryEntry {
    value_type: ValueType,
    protection: ProtectionLevel,
    values: Vec<RuntimeValue>,
    depth: usize,
}

fn apd_records(path: &str) -> Result<Vec<Statement>, RuntimeError> {
    let source = fs::read_to_string(path)
        .map_err(|error| RuntimeError::Message(format!("data file `{path}` could not be read: {error}")))?;
    let program = apl_parser::parse_program(&source).map_err(|error| {
        RuntimeError::Message(format!(
            "invalid APD file `{path}` at {}:{}: {}",
            error.line, error.column, error.message
        ))
    })?;
    if program.statements.iter().all(|statement| matches!(
        statement,
        Statement::VariableDecl(_) | Statement::ListDecl(_) | Statement::DictDecl(_)
    )) {
        Ok(program.statements)
    } else {
        Err(RuntimeError::Message(format!(
            "APD file `{path}` may contain only typed, list, and dict declarations"
        )))
    }
}

fn apd_protection(kind: VariableKind) -> ProtectionLevel {
    match kind {
        VariableKind::Av => ProtectionLevel::Av,
        VariableKind::Asv => ProtectionLevel::Asv,
        VariableKind::Sasv => ProtectionLevel::Sasv,
    }
}

fn apd_value(expression: &Expression) -> Result<RuntimeValue, RuntimeError> {
    match expression {
        Expression::Literal(value) => Ok(RuntimeValue::from_ast(value.clone())),
        Expression::None => Ok(RuntimeValue::none(ProtectionLevel::Av)),
        Expression::ListLiteral(elements) => {
            let values = elements
                .iter()
                .map(|element| {
                    let value = apd_value(&element.value)?;
                    Ok(match element.protection {
                        Some(protection) => value.with_protection(protection),
                        None => value,
                    })
                })
                .collect::<Result<Vec<_>, RuntimeError>>()?;
            Ok(RuntimeValue::list(values))
        }
        _ => Err(RuntimeError::Message(
            "APD values may not execute expressions or reference program state".to_owned(),
        )),
    }
}

fn apd_statement_value(statement: &Statement) -> Result<RuntimeValue, RuntimeError> {
    match statement {
        Statement::VariableDecl(decl) => {
            if decl.kind == VariableKind::Sasv {
                return Err(RuntimeError::Message(
                    "SASV values require an explicit sealed APD operation".to_owned(),
                ));
            }
            Ok(apd_value(&decl.initial_value)?.with_protection(apd_protection(decl.kind)))
        }
        Statement::ListDecl(decl) => {
            let value = RuntimeValue::list(
                decl.elements
                    .iter()
                    .map(|element| {
                        let value = apd_value(&element.value)?;
                        Ok(match element.protection {
                            Some(ProtectionLevel::Sasv) => {
                                return Err(RuntimeError::Message(
                                    "SASV values require an explicit sealed APD operation".to_owned(),
                                ))
                            }
                            Some(protection) => value.with_protection(protection),
                            None => value,
                        })
                    })
                    .collect::<Result<Vec<_>, RuntimeError>>()?,
            );
            Ok(value)
        }
        Statement::DictDecl(decl) => {
            let mut entries = HashMap::new();
            let mut protection = ProtectionLevel::Av;
            for entry in &decl.entries {
                if entry.kind == VariableKind::Sasv {
                    return Err(RuntimeError::Message(
                        "SASV values require an explicit sealed APD operation".to_owned(),
                    ));
                }
                let entry_protection = apd_protection(entry.kind);
                let mut values = Vec::with_capacity(entry.reserves.len() + 1);
                for expression in std::iter::once(&entry.value).chain(entry.reserves.iter()) {
                    values.push(apd_value(expression)?.with_protection(entry_protection));
                }
                protection = protection.max(entry_protection);
                if entries.insert(
                    DictionaryKey::Text(entry.key.clone()),
                    RuntimeDictionaryEntry { value_type: entry.value_type, protection: entry_protection, values, depth: 0 },
                ).is_some() {
                    return Err(RuntimeError::Message(format!("duplicate APD dict key `{}`", entry.key)));
                }
            }
            Ok(RuntimeValue::new(
                RuntimeData::Dict(Arc::new(RuntimeDictionary { entries, depth: 0 })),
                protection,
            ))
        }
        _ => Err(RuntimeError::Message("invalid APD record".to_owned())),
    }
}

impl RuntimeData {
    fn type_name(&self) -> &'static str {
        match self {
            Self::FromEnd(_) => "Index",
            Self::Int(_) => "Int",
            Self::Float(_) => "Float",
            Self::Bool(_) => "Bool",
            Self::Str(_) => "Str",
            Self::Bytes(_) => "Bytes",
            Self::Json(_) => "Json",
            Self::List(_) => "List",
            Self::Dict(_) => "Dict",
            Self::None => "NONE",
        }
    }
}

fn train_transferable_value(value: &RuntimeValue) -> bool {
    match &value.data {
        RuntimeData::List(items) => {
            let is_raw_descriptor = items.first().is_some_and(|item| {
                matches!(&item.data, RuntimeData::Str(marker) if marker.as_str() == DESCRIPTOR_MAGIC)
            });
            !is_raw_descriptor && items.iter().all(train_transferable_value)
        }
        RuntimeData::Dict(_) | RuntimeData::FromEnd(_) => false,
        RuntimeData::Int(_) | RuntimeData::Float(_) | RuntimeData::Bool(_)
        | RuntimeData::Str(_) | RuntimeData::Bytes(_) | RuntimeData::Json(_)
        | RuntimeData::None => true,
    }
}

fn runtime_descriptor(descriptor: Descriptor) -> RuntimeValue {
    RuntimeValue::list(vec![
        RuntimeValue::str(DESCRIPTOR_MAGIC.to_owned()),
        RuntimeValue::new(RuntimeData::Int(descriptor.id), ProtectionLevel::Av),
        RuntimeValue::new(RuntimeData::Int(descriptor.address), ProtectionLevel::Av),
        RuntimeValue::str(descriptor.origin.name().to_owned()),
    ])
}

fn runtime_int(value: &RuntimeValue, label: &str) -> Result<i64, RuntimeError> {
    match value.data {
        RuntimeData::Int(value) => Ok(value),
        _ => Err(RuntimeError::Message(format!("{label} must be Int"))),
    }
}

fn runtime_str(value: &RuntimeValue, label: &str) -> Result<String, RuntimeError> {
    match &value.data {
        RuntimeData::Str(value) => Ok(value.as_str().to_owned()),
        _ => Err(RuntimeError::Message(format!("{label} must be Str"))),
    }
}

fn runtime_bool_value(value: &RuntimeValue, label: &str) -> Result<bool, RuntimeError> {
    match value.data {
        RuntimeData::Bool(value) => Ok(value),
        _ => Err(RuntimeError::Message(format!("{label} must be Bool"))),
    }
}

fn net_public(value: &RuntimeValue, label: &str) -> Result<(), RuntimeError> {
    if value.effective_protection() != ProtectionLevel::Av {
        return Err(RuntimeError::Message(format!("refusing secret {label}")));
    }
    Ok(())
}

fn net_port(value: &RuntimeValue, label: &str) -> Result<u16, RuntimeError> {
    let port = runtime_int(value, label)?;
    u16::try_from(port)
        .map_err(|_| RuntimeError::Message(format!("{label} must be between 0 and 65535")))
}

fn runtime_hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            #[cfg(unix)]
            {
                std::fs::read_to_string("/etc/hostname")
                    .ok()
                    .map(|value| value.trim().to_owned())
                    .filter(|value| !value.is_empty())
            }
            #[cfg(not(unix))]
            {
                None
            }
        })
        .unwrap_or_default()
}

fn runtime_pointer_id(table: &RawMemoryTable, value: &RuntimeValue) -> Result<i64, RuntimeError> {
    if let RuntimeData::List(values) = &value.data {
        if values.len() == 4
            && matches!(&values[0].data, RuntimeData::Str(magic) if magic.as_str() == DESCRIPTOR_MAGIC)
        {
            return runtime_int(&values[1], "raw-memory descriptor ID");
        }
    }
    let number = runtime_int(value, "raw-memory target")?;
    table.resolve_number(number).map_err(RuntimeError::Message)
}

fn runtime_signature(value: &RuntimeValue) -> Result<Option<AbiSignature>, RuntimeError> {
    if matches!(value.data, RuntimeData::None) {
        return Ok(None);
    }
    let RuntimeData::List(parts) = &value.data else {
        return Err(RuntimeError::Message(
            "memory::load ABI must be NONE or [convention, argument_types, result_type]".to_owned(),
        ));
    };
    if parts.len() != 3 {
        return Err(RuntimeError::Message(
            "memory::load ABI must contain convention, argument types, and result type".to_owned(),
        ));
    }
    Ok(Some(AbiSignature {
        convention: runtime_str(&parts[0], "ABI convention")?,
        argument_types: runtime_string_list(&parts[1], "ABI argument types")?,
        result_type: runtime_str(&parts[2], "ABI result type")?,
    }))
}

fn runtime_string_list(value: &RuntimeValue, label: &str) -> Result<Vec<String>, RuntimeError> {
    let RuntimeData::List(values) = &value.data else {
        return Err(RuntimeError::Message(format!("{label} must be List")));
    };
    values
        .iter()
        .map(|value| runtime_str(value, label))
        .collect()
}

fn runtime_process_output(output: apl_windows::ProcessOutput) -> RuntimeValue {
    RuntimeValue::list(vec![
        RuntimeValue::new(RuntimeData::Int(output.exit_code), ProtectionLevel::Av),
        RuntimeValue::str(output.stdout),
        RuntimeValue::str(output.stderr),
    ])
}

fn runtime_process_snapshot(snapshot: apl_windows::ProcessSnapshot) -> RuntimeValue {
    RuntimeValue::list(vec![
        RuntimeValue::new(RuntimeData::Bool(snapshot.running), ProtectionLevel::Av),
        snapshot
            .exit_code
            .map(|code| RuntimeValue::new(RuntimeData::Int(code), ProtectionLevel::Av))
            .unwrap_or_else(|| RuntimeValue::none(ProtectionLevel::Av)),
        RuntimeValue::str(snapshot.stdout),
        RuntimeValue::str(snapshot.stderr),
    ])
}

fn runtime_accelerator_entries(
    value: &RuntimeValue,
) -> Result<Vec<apl_windows::AcceleratorEntry>, RuntimeError> {
    let RuntimeData::List(entries) = &value.data else {
        return Err(RuntimeError::Message(
            "windows::create_accelerators entries must be List".to_owned(),
        ));
    };
    entries
        .iter()
        .map(|entry| {
            let RuntimeData::List(parts) = &entry.data else {
                return Err(RuntimeError::Message(
                    "each accelerator entry must be [key, command, modifiers]".to_owned(),
                ));
            };
            if parts.len() != 3 {
                return Err(RuntimeError::Message(
                    "each accelerator entry must be [key, command, modifiers]".to_owned(),
                ));
            }
            Ok(apl_windows::AcceleratorEntry {
                key: runtime_int(&parts[0], "accelerator key")?,
                command: runtime_int(&parts[1], "accelerator command")?,
                modifiers: runtime_int(&parts[2], "accelerator modifiers")?,
            })
        })
        .collect()
}

fn runtime_call_arguments(
    table: &RawMemoryTable,
    value: &RuntimeValue,
) -> Result<Vec<i64>, RuntimeError> {
    let RuntimeData::List(values) = &value.data else {
        return Err(RuntimeError::Message(
            "call arguments must be List".to_owned(),
        ));
    };
    values
        .iter()
        .map(|value| {
            if matches!(value.data, RuntimeData::List(_)) {
                let id = runtime_pointer_id(table, value)?;
                return table
                    .live_descriptor(id)
                    .map(|descriptor| descriptor.address)
                    .map_err(RuntimeError::Message);
            }
            runtime_int(value, "call argument")
        })
        .collect()
}

fn runtime_windows_call_arguments(
    table: &RawMemoryTable,
    procedure: i64,
    value: &RuntimeValue,
) -> Result<Vec<i64>, RuntimeError> {
    let RuntimeData::List(values) = &value.data else {
        return Err(RuntimeError::Message(
            "windows::call arguments must be List".to_owned(),
        ));
    };
    let signature = table
        .abi_signature(procedure)
        .map_err(RuntimeError::Message)?;
    if values.len() != signature.argument_types.len() {
        return Err(RuntimeError::Message(format!(
            "windows::call expected {} arguments, got {}",
            signature.argument_types.len(),
            values.len()
        )));
    }
    values
        .iter()
        .zip(signature.argument_types.iter())
        .map(|(value, abi_type)| {
            if abi_type == "Ptr" {
                if matches!(value.data, RuntimeData::Int(0)) {
                    return Ok(0);
                }
                if matches!(value.data, RuntimeData::List(_)) {
                    let id = runtime_pointer_id(table, value)?;
                    return table
                        .live_descriptor(id)
                        .map(|descriptor| descriptor.address)
                        .map_err(RuntimeError::Message);
                }
                return Err(RuntimeError::Message(
                    "foreign Ptr argument must be a live pointer/handle descriptor or 0".to_owned(),
                ));
            }
            runtime_int(value, "windows::call argument")
        })
        .collect()
}

fn runtime_scope_policy(value: &RuntimeValue) -> Result<ScopePolicy, RuntimeError> {
    let names = runtime_string_list(value, "raw-memory scope policy")?;
    Ok(ScopePolicy {
        marked: names.iter().any(|name| name == "marked"),
        collector: names.iter().any(|name| name == "collector"),
        flee: names.iter().any(|name| name == "flee"),
    })
}

fn collect_runtime_pointer_roots(value: &RuntimeValue, roots: &mut BTreeSet<i64>) {
    if let RuntimeData::Dict(dictionary) = &value.data {
        for entry in dictionary.entries.values() {
            for value in &entry.values { collect_runtime_pointer_roots(value, roots); }
        }
        return;
    }
    let RuntimeData::List(values) = &value.data else {
        return;
    };
    if values.len() == 4
        && matches!(&values[0].data, RuntimeData::Str(magic) if magic.as_str() == DESCRIPTOR_MAGIC)
    {
        if let RuntimeData::Int(id) = values[1].data {
            roots.insert(id);
        }
    }
    for value in values.iter() {
        collect_runtime_pointer_roots(value, roots);
    }
}

enum Flow {
    None,
    Break,
    Continue,
    Return(RuntimeValue),
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
struct BlockFrame {
    block_id: BlockId,
    pc: usize,
    loop_iterations: HashMap<usize, i64>,
    loop_limits: HashMap<usize, i64>,
}

#[derive(Debug, Clone, PartialEq)]
struct DecoratorStepFrame {
    block: BlockFrame,
    kind: DecoratorStepFrameKind,
}

#[derive(Debug, Clone, PartialEq)]
enum DecoratorStepFrameKind {
    Root,
    Scoped,
    Loop { continue_pc: usize, break_pc: usize },
    Pick { items: Vec<RuntimeValue>, next: usize, item_name: String, body: BlockId },
}

#[derive(Debug, Clone, PartialEq)]
struct DecoratorStepRun {
    function_name: String,
    display_name: String,
    function: CompiledFunction,
    call_protection: ProtectionLevel,
    frames: Vec<DecoratorStepFrame>,
    scopes: Vec<HashMap<String, RuntimeValue>>,
    outer_scope_count: usize,
    absolute: HashMap<String, AbsoluteSlot>,
    lists: HashMap<String, RuntimeValue>,
    local_absolute_names: HashSet<String>,
    result: Option<RuntimeValue>,
    finished: bool,
    pending_call_pc: Option<usize>,
    pending_call_names: Vec<String>,
    pending_call_index: usize,
    depth: usize,
}

fn decorator_expression_calls(expression: &CompiledExpression, calls: &mut Vec<String>) {
    calls.extend(expression.ops.iter().filter_map(|op| match op {
        ExpressionOp::Call { name, .. } => Some(name.clone()),
        _ => None,
    }));
}

fn decorator_statement_calls(op: &StatementOp) -> Vec<String> {
    let mut calls = Vec::new();
    match op {
        StatementOp::VariableDecl(decl) => decorator_expression_calls(&decl.initial_value, &mut calls),
        StatementOp::InferredDecl { initial_value, .. }
        | StatementOp::VTimeDecl(CompiledVTimeDecl { initial_value, .. })
        | StatementOp::Out(initial_value)
        | StatementOp::Fail(initial_value)
        | StatementOp::Return(initial_value)
        | StatementOp::SetVisibleValue(initial_value) => decorator_expression_calls(initial_value, &mut calls),
        StatementOp::ListDecl(decl) => {
            for element in &decl.elements { decorator_expression_calls(&element.value, &mut calls); }
        }
        StatementOp::DictDecl(decl) => {
            for entry in &decl.entries {
                decorator_expression_calls(&entry.value, &mut calls);
                for reserve in &entry.reserves { decorator_expression_calls(reserve, &mut calls); }
            }
        }
        StatementOp::SetDictElement { key, value, .. } => {
            decorator_expression_calls(key, &mut calls);
            decorator_expression_calls(value, &mut calls);
        }
        StatementOp::Assignment(assignment) => decorator_expression_calls(&assignment.value, &mut calls),
        StatementOp::AddToList { element, .. } => decorator_expression_calls(&element.value, &mut calls),
        StatementOp::SetListElement { index, element, .. } => {
            decorator_expression_calls(index, &mut calls);
            decorator_expression_calls(&element.value, &mut calls);
        }
        StatementOp::Expression(expression)
        | StatementOp::JumpIfFalse { condition: expression, .. } => decorator_expression_calls(expression, &mut calls),
        StatementOp::LoopCheck { condition, limit, .. } => {
            decorator_expression_calls(condition, &mut calls);
            decorator_expression_calls(limit, &mut calls);
        }
        StatementOp::Stop(reason) => {
            if let Some(reason) = reason { decorator_expression_calls(reason, &mut calls); }
        }
        StatementOp::ErrorReturn { message, code } => {
            decorator_expression_calls(message, &mut calls);
            decorator_expression_calls(code, &mut calls);
        }
        StatementOp::Pick { value, .. } | StatementOp::Match { value, .. } => {
            decorator_expression_calls(value, &mut calls);
        }
        StatementOp::SecretVisibleProjection { source, bounds, .. } => {
            decorator_expression_calls(source, &mut calls);
            if let Some((min, max)) = bounds {
                decorator_expression_calls(min, &mut calls);
                decorator_expression_calls(max, &mut calls);
            }
        }
        StatementOp::TimedIf { branches, .. } => {
            for (condition, _) in branches { decorator_expression_calls(condition, &mut calls); }
        }
        StatementOp::TrainGo { guard, .. } => {
            if let Some(guard) = guard { decorator_expression_calls(guard, &mut calls); }
        }
        StatementOp::InfoAssignment(_) | StatementOp::SecretUp(_) | StatementOp::Jump { .. }
        | StatementOp::ExecScopedBlock(_) | StatementOp::ExecLoopBody { .. } | StatementOp::Break
        | StatementOp::Continue => {}
    }
    calls
}

fn decorator_local_absolute_names(program: &CompiledProgram, root: BlockId) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut pending = vec![root];
    let mut visited = HashSet::new();
    while let Some(block_id) = pending.pop() {
        if !visited.insert(block_id) { continue; }
        let Some(block) = program.blocks.get(block_id) else { continue; };
        for op in &program.code[block.start..block.end] {
            match op {
                StatementOp::VariableDecl(decl) => { names.insert(decl.name.clone()); }
                StatementOp::InferredDecl { name, .. } => { names.insert(name.clone()); }
                StatementOp::ExecScopedBlock(body) | StatementOp::ExecLoopBody { body, .. }
                | StatementOp::Pick { body, .. } => pending.push(*body),
                StatementOp::Match { cases, default_body, .. } => {
                    pending.extend(cases.iter().map(|(_, body)| *body));
                    pending.extend(default_body.iter().copied());
                }
                StatementOp::SecretVisibleProjection { body, .. } => pending.push(*body),
                StatementOp::TimedIf { branches, else_body } => {
                    pending.extend(branches.iter().map(|(_, body)| *body));
                    pending.push(*else_body);
                }
                _ => {}
            }
        }
    }
    names
}

impl<'a, 'debug> Runtime<'a, 'debug> {
    fn new(input: Vec<String>) -> Self {
        Self::new_with_arguments(input, NumberedInputArguments::default())
    }

    fn new_with_arguments(input: Vec<String>, arguments: NumberedInputArguments) -> Self {
        Self {
            program: None,
            absolute: HashMap::new(),
            lists: HashMap::new(),
            scopes: Vec::new(),
            input: RuntimeInput::new(input, arguments),
            stdout: String::new(),
            stopped: false,
            debug_hook: None,
            call_stack: Vec::new(),
            decorator_runs: HashMap::new(),
            next_decorator_run: 1,
            timer: TimerState::default(),
            net: NetHost::new(),
            raw_memory: RawMemoryTable::new(),
            windows: WindowsHost::default(),
            train_context: None,
            train_spawns: Vec::new(),
            train_join: None,
            train_joined_status: HashMap::new(),
            train_recover: None,
            train_cancels: Vec::new(),
            tainted_station_ids: HashSet::new(),
            secret_visible_depth: 0,
            secret_visible_capture: None,
            secret_visible_type: None,
            secret_visible_bounds: None,
        }
    }

    fn new_debug(
        input: Vec<String>,
        hook: &'debug mut (dyn FnMut(&DebugSnapshot) -> DebugAction + Send),
    ) -> Self {
        let mut runtime = Self::new(input);
        runtime.debug_hook = Some(hook);
        runtime
    }

    /// Station and train field blocks use the ordinary List declaration path,
    /// which stores lists in a VM scope. Field lists must instead be persistent
    /// named slots so they can travel with a train or remain at a station.
    fn promote_declared_lists(&mut self) {
        for scope in self.scopes.drain(..) {
            self.lists.extend(scope);
        }
    }

    fn raw_memory_roots(&self) -> BTreeSet<i64> {
        let mut roots = BTreeSet::new();
        for slot in self.absolute.values() {
            collect_runtime_pointer_roots(&slot.current, &mut roots);
        }
        for value in self.lists.values() {
            collect_runtime_pointer_roots(value, &mut roots);
        }
        for scope in &self.scopes {
            for value in scope.values() {
                collect_runtime_pointer_roots(value, &mut roots);
            }
        }
        roots
    }

    fn run(&mut self, program: &'a CompiledProgram) -> Result<RunOutput, RuntimeError> {
        self.program = Some(ProgramHandle::Borrowed(program));
        self.run_entry(program.entry)
    }

    fn run_shared(&mut self, program: Arc<CompiledProgram>) -> Result<RunOutput, RuntimeError> {
        let entry = program.entry;
        self.program = Some(ProgramHandle::Shared(program));
        self.run_entry(entry)
    }

    fn run_entry(&mut self, entry: BlockId) -> Result<RunOutput, RuntimeError> {
        match self.exec_active_block(entry)? {
            Flow::None | Flow::Stop => Ok(RunOutput {
                stdout: self.stdout.clone(),
            }),
            Flow::Break => Err(RuntimeError::Message("break outside loop".to_owned())),
            Flow::Continue => Err(RuntimeError::Message("continue outside loop".to_owned())),
            Flow::Return(_) => Err(RuntimeError::Message("return outside function".to_owned())),
        }
    }

    fn exec_block(&mut self, block_id: BlockId) -> Result<Flow, RuntimeError> {
        let block = self
            .program
            .as_ref()
            .and_then(|program| program.blocks.get(block_id))
            .ok_or_else(|| RuntimeError::Message(format!("unknown block `{block_id}`")))?;
        let mut frame = BlockFrame {
            block_id,
            pc: block.start,
            loop_iterations: HashMap::new(),
            loop_limits: HashMap::new(),
        };

        while let Some((_, op)) = self.next_statement_op(&mut frame)? {
            let flow = self.exec_statement_op(&mut frame, &op)?;
            if self.stopped {
                return Ok(Flow::Stop);
            }
            if !matches!(flow, Flow::None) {
                return Ok(flow);
            }
        }
        Ok(Flow::None)
    }

    fn exec_debug_block(&mut self, block_id: BlockId) -> Result<Flow, RuntimeError> {
        let block = self
            .program
            .as_ref()
            .and_then(|program| program.blocks.get(block_id))
            .ok_or_else(|| RuntimeError::Message(format!("unknown block `{block_id}`")))?;
        let mut frame = BlockFrame {
            block_id,
            pc: block.start,
            loop_iterations: HashMap::new(),
            loop_limits: HashMap::new(),
        };

        while let Some((pc, op)) = self.next_statement_op(&mut frame)? {
            if self.debug_before(pc) == DebugAction::Stop {
                self.stopped = true;
                return Ok(Flow::Stop);
            }
            let flow = self.exec_statement_op(&mut frame, &op)?;
            if self.stopped {
                return Ok(Flow::Stop);
            }
            if !matches!(flow, Flow::None) {
                return Ok(flow);
            }
        }
        Ok(Flow::None)
    }

    fn exec_active_block(&mut self, block_id: BlockId) -> Result<Flow, RuntimeError> {
        if self.debug_hook.is_some() {
            self.exec_debug_block(block_id)
        } else {
            self.exec_block(block_id)
        }
    }

    fn next_statement_op(
        &self,
        frame: &mut BlockFrame,
    ) -> Result<Option<(usize, StatementOp)>, RuntimeError> {
        let block = self
            .program
            .as_ref()
            .and_then(|program| program.blocks.get(frame.block_id))
            .ok_or_else(|| RuntimeError::Message(format!("unknown block `{}`", frame.block_id)))?;
        if frame.pc >= block.end {
            return Ok(None);
        }
        let pc = frame.pc;
        let op = self
            .program
            .as_ref()
            .and_then(|program| program.code.get(frame.pc))
            .cloned()
            .ok_or_else(|| RuntimeError::Message(format!("unknown pc `{}`", frame.pc)))?;
        frame.pc += 1;
        Ok(Some((pc, op)))
    }

    fn debug_before(&mut self, pc: usize) -> DebugAction {
        let Some(location) = self
            .program
            .as_ref()
            .and_then(|program| program.source_locations.get(pc))
            .and_then(Option::as_ref)
            .cloned()
        else {
            return DebugAction::Continue;
        };
        let snapshot = self.debug_snapshot(location);
        self.debug_hook
            .as_mut()
            .map_or(DebugAction::Continue, |hook| hook(&snapshot))
    }

    fn debug_snapshot(&self, location: DebugSourceLocation) -> DebugSnapshot {
        let mut visible = HashMap::new();
        for (name, slot) in &self.absolute {
            visible.insert(name.clone(), debug_variable(name, &slot.current));
        }
        for (name, value) in &self.lists {
            visible.insert(name.clone(), debug_variable(name, value));
        }
        for scope in &self.scopes {
            for (name, value) in scope {
                visible.insert(name.clone(), debug_variable(name, value));
            }
        }
        let mut variables = visible.into_values().collect::<Vec<_>>();
        variables.sort_by(|left, right| left.name.cmp(&right.name));
        DebugSnapshot {
            location,
            call_stack: self.call_stack.clone(),
            variables,
            stdout: self.stdout.clone(),
        }
    }

    fn exec_scoped_block(&mut self, block_id: BlockId) -> Result<Flow, RuntimeError> {
        self.with_scope(|runtime| runtime.exec_active_block(block_id))
    }

    /// Execute one timed branch in isolation. Red-zone bodies can only write
    /// the VISIBLE capture, so running every branch is side-effect free apart
    /// from the temporary capture and gives TIMED_IF a fixed work shape.
    fn exec_timed_branch(&mut self, block_id: BlockId) -> Result<Option<VisibleCapture>, RuntimeError> {
        let previous_capture = self.secret_visible_capture.take();
        self.secret_visible_capture = None;
        let result = self.exec_scoped_block(block_id);
        let capture = self.secret_visible_capture.take();
        self.secret_visible_capture = previous_capture;
        let flow = result?;
        if !matches!(flow, Flow::None) {
            return Err(RuntimeError::Message(
                "TIMED_IF branch cannot control program flow".to_owned(),
            ));
        }
        Ok(capture)
    }

    fn exec_statement_op(
        &mut self,
        frame: &mut BlockFrame,
        op: &StatementOp,
    ) -> Result<Flow, RuntimeError> {
        match op {
            StatementOp::VariableDecl(decl) => {
                let protection = variable_kind_protection(decl.kind);
                let value = self
                    .eval_for_type(&decl.initial_value, decl.value_type, protection)?
                    .with_protection(protection);
                self.absolute.insert(
                    decl.name.clone(),
                    AbsoluteSlot {
                        kind: decl.kind,
                        value_type: decl.value_type,
                        initial: value.clone(),
                        current: value,
                    },
                );
                Ok(Flow::None)
            }
            StatementOp::InferredDecl { name, initial_value } => {
                let value = self.eval_expression(initial_value)?;
                if value.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message(format!("secret expression cannot initialize `{name}` with `:=`")));
                }
                let value_type = match &value.data {
                    RuntimeData::Int(_) => ValueType::Int,
                    RuntimeData::Float(_) => ValueType::Float,
                    RuntimeData::Bool(_) => ValueType::Bool,
                    RuntimeData::Str(_) => ValueType::Str,
                    RuntimeData::Bytes(_) => ValueType::Bytes,
                    RuntimeData::Json(_) => ValueType::Json,
                    RuntimeData::List(_) => ValueType::List,
                    RuntimeData::Dict(_) => ValueType::Dict,
                    RuntimeData::None | RuntimeData::FromEnd(_) => return Err(RuntimeError::Message(format!("cannot infer a static type for `{name}`"))),
                };
                if matches!(value_type, ValueType::List | ValueType::Dict) {
                    self.declare_vtime(name.clone(), value);
                } else {
                    self.absolute.insert(name.clone(), AbsoluteSlot {
                        kind: VariableKind::Av, value_type, initial: value.clone(), current: value,
                    });
                }
                Ok(Flow::None)
            }
            StatementOp::ListDecl(decl) => {
                let values = decl
                    .elements
                    .iter()
                    .map(|element| self.eval_list_element(element))
                    .collect::<Result<Vec<_>, _>>()?;
                // A List declared in a function belongs to that invocation,
                // not to a global name table shared by recursive calls.
                self.declare_vtime(decl.name.clone(), RuntimeValue::list(values));
                Ok(Flow::None)
            }
            StatementOp::DictDecl(decl) => {
                let mut dictionary = RuntimeDictionary::default();
                for entry in &decl.entries {
                    let entry_protection = variable_kind_protection(entry.kind);
                    let mut values = Vec::new();
                    for expression in std::iter::once(&entry.value).chain(&entry.reserves) {
                        values.push(self.eval_for_type(expression, entry.value_type, entry_protection)?
                            .with_protection(entry_protection));
                    }
                    dictionary.entries.insert(DictionaryKey::Text(entry.key.clone()), RuntimeDictionaryEntry {
                        value_type: entry.value_type, protection: entry_protection, values, depth: 0,
                    });
                }
                self.declare_vtime(decl.name.clone(), RuntimeValue::new(RuntimeData::Dict(Arc::new(dictionary)), ProtectionLevel::Av));
                Ok(Flow::None)
            }
            StatementOp::SetDictElement { dict_name, key, value } => {
                let key = self.eval_expression(key)?;
                let value = self.eval_expression(value)?;
                self.set_dict_element(dict_name, key, value)?;
                Ok(Flow::None)
            }
            StatementOp::VTimeDecl(decl) => {
                let value = self.eval_expression(&decl.initial_value)?;
                self.declare_vtime(decl.name.clone(), value);
                Ok(Flow::None)
            }
            StatementOp::Assignment(assignment) => {
                self.exec_assignment(assignment)?;
                Ok(Flow::None)
            }
            StatementOp::SecretVisibleProjection { source, source_name, value_type, bounds, body } => {
                let source_value = self.eval_expression(source)?;
                if source_value.effective_protection() != ProtectionLevel::Asv {
                    return Err(RuntimeError::Message(
                        "secret red zone source must be ASV".to_owned(),
                    ));
                }
                let active_bounds = if let Some((min, max)) = bounds {
                    let min = self.eval_expression(min)?;
                    let max = self.eval_expression(max)?;
                    if min.effective_protection() != ProtectionLevel::Av || max.effective_protection() != ProtectionLevel::Av {
                        return Err(RuntimeError::Message("AUTO_VISIBLE_INT bounds must be public".to_owned()));
                    }
                    let min = runtime_int(&min, "AUTO_VISIBLE_INT min")?;
                    let max = runtime_int(&max, "AUTO_VISIBLE_INT max")?;
                    if min > max {
                        return Err(RuntimeError::Message("AUTO_VISIBLE_INT min must not exceed max".to_owned()));
                    }
                    Some((min, max))
                } else {
                    None
                };
                let previous_capture = self.secret_visible_capture.take();
                let previous_type = self.secret_visible_type.replace(*value_type);
                let previous_bounds = std::mem::replace(&mut self.secret_visible_bounds, active_bounds);
                self.secret_visible_depth += 1;
                let result = self.exec_active_block(*body);
                self.secret_visible_depth = self.secret_visible_depth.saturating_sub(1);
                let capture = self.secret_visible_capture.take();
                self.secret_visible_capture = previous_capture;
                self.secret_visible_type = previous_type;
                self.secret_visible_bounds = previous_bounds;
                let flow = result?;
                if !matches!(flow, Flow::None) {
                    return Err(RuntimeError::Message(
                        "red zone body cannot control program flow".to_owned(),
                    ));
                }
                let Some(capture) = capture else {
                    return Err(RuntimeError::Message(
                        "secret red zone did not assign VISIBLE".to_owned(),
                    ));
                };
                match capture {
                    VisibleCapture::Flag(value) if *value_type == ValueType::Bool => self.set_visible_flag(source_name, value)?,
                    VisibleCapture::Int(value) if *value_type == ValueType::Int => self.set_visible_int(source_name, value)?,
                    _ => return Err(RuntimeError::Message("visible projection has the wrong type".to_owned())),
                }
                Ok(Flow::None)
            }
            StatementOp::SetVisibleValue(expression) => {
                if self.secret_visible_depth == 0 {
                    return Err(RuntimeError::Message(
                        "VISIBLE assignment is only valid inside a secret red zone".to_owned(),
                    ));
                }
                let value = self.eval_expression(expression)?;
                if value.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("VISIBLE must be assigned a public value".to_owned()));
                }
                self.secret_visible_capture = Some(match self.secret_visible_type {
                    Some(ValueType::Bool) => VisibleCapture::Flag(runtime_bool_value(&value, "VISIBLE")?),
                    Some(ValueType::Int) => {
                        let number = runtime_int(&value, "VISIBLE")?;
                        let (min, max) = self.secret_visible_bounds.ok_or_else(|| RuntimeError::Message("AUTO_VISIBLE_INT has no range".to_owned()))?;
                        if number < min || number > max {
                            return Err(RuntimeError::Message("VISIBLE integer is outside the declared range".to_owned()));
                        }
                        VisibleCapture::Int(number)
                    }
                    _ => return Err(RuntimeError::Message("VISIBLE assignment is outside a secret red zone".to_owned())),
                });
                Ok(Flow::None)
            }
            StatementOp::TimedIf { branches, else_body } => {
                let mut conditions = Vec::with_capacity(branches.len());
                for (condition, _) in branches {
                    // Evaluate every condition, including conditions after
                    // the first match, so the selected secret path does not
                    // change the amount of work performed.
                    conditions.push(self.eval_bool(condition)?);
                }
                let mut captures = Vec::with_capacity(branches.len() + 1);
                for (_, body) in branches {
                    captures.push(self.exec_timed_branch(*body)?);
                }
                captures.push(self.exec_timed_branch(*else_body)?);
                // Do not use `Iterator::position`: it stops at the first
                // secret-dependent match.  The conditions and all branch
                // bodies have already been evaluated; selection must also
                // inspect the complete vector before choosing the first
                // matching capture.
                let mut selected = branches.len();
                for (index, matched) in conditions.iter().enumerate() {
                    let unset = usize::from(selected == branches.len());
                    let hit = usize::from(*matched);
                    let choose = unset & hit;
                    selected = choose * index + (1 - choose) * selected;
                }
                let Some(capture) = captures[selected] else {
                    return Err(RuntimeError::Message(
                        "TIMED_IF branch did not assign VISIBLE".to_owned(),
                    ));
                };
                self.secret_visible_capture = Some(capture);
                Ok(Flow::None)
            }
            StatementOp::InfoAssignment(assignment) => {
                let Some(slot) = self.absolute.get(&assignment.source) else {
                    return Err(RuntimeError::Message(format!(
                        "unknown absolute variable `{}`",
                        assignment.source
                    )));
                };
                let type_name = slot.value_type.to_string();
                let protection_name = slot.kind.to_string();
                self.assign_existing(&assignment.type_target, RuntimeValue::str(type_name))?;
                self.assign_existing(
                    &assignment.protection_target,
                    RuntimeValue::str(protection_name),
                )?;
                Ok(Flow::None)
            }
            StatementOp::AddToList { list_name, element } => {
                let value = self.eval_list_element(element)?;
                self.add_to_list(list_name, value)?;
                Ok(Flow::None)
            }
            StatementOp::SetListElement {
                list_name,
                index,
                element,
            } => {
                let index = self.eval_expression(index)?;
                let value = self.eval_list_element(element)?;
                self.set_list_element(list_name, index, value)?;
                Ok(Flow::None)
            }
            StatementOp::Expression(expression) => {
                self.eval_expression(expression)?;
                Ok(Flow::None)
            }
            StatementOp::SecretUp(name) => {
                let Some(slot) = self.absolute.get_mut(name) else {
                    return Err(RuntimeError::Message(format!(
                        "unknown absolute variable `{name}`"
                    )));
                };
                if slot.current.visible_flag.is_some() || slot.initial.visible_flag.is_some()
                    || slot.current.visible_int.is_some() || slot.initial.visible_int.is_some() {
                    return Err(RuntimeError::Message(format!(
                        "cannot secretup `{name}` while its visible projection is active; call secret::SET_VISIBLE_NONE first"
                    )));
                }
                slot.kind = match slot.kind {
                    VariableKind::Av => VariableKind::Asv,
                    VariableKind::Asv => VariableKind::Sasv,
                    VariableKind::Sasv => {
                        return Err(RuntimeError::Message(format!("`{name}` is already SASV")))
                    }
                };
                let protection = variable_kind_protection(slot.kind);
                slot.current.protection = protection;
                slot.initial.protection = protection;
                Ok(Flow::None)
            }
            StatementOp::Out(expression) => {
                let value = self.eval_expression(expression)?;
                if value.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message(
                        "refusing to output secret value".to_owned(),
                    ));
                }
                self.stdout.push_str(&value.render());
                Ok(Flow::None)
            }
            StatementOp::Stop(reason) => {
                if let Some(reason) = reason {
                    let value = self.eval_expression(reason)?;
                    if value.effective_protection() != ProtectionLevel::Av {
                        return Err(RuntimeError::Message(
                            "refusing to stop with secret reason".to_owned(),
                        ));
                    }
                    self.stdout.push_str(&value.render());
                    self.stdout.push('\n');
                }
                self.stopped = true;
                Ok(Flow::Stop)
            }
            StatementOp::Fail(reason) => {
                let value = self.eval_expression(reason)?;
                if value.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message(
                        "refusing to fail with secret reason".to_owned(),
                    ));
                }
                Err(RuntimeError::Failed(value.render()))
            }
            StatementOp::ErrorReturn { message, code } => {
                let message = self.eval_expression(message)?;
                if message.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message(
                        "refusing to return secret ERR message".to_owned(),
                    ));
                }
                let RuntimeData::Str(message) = message.data else {
                    return Err(RuntimeError::Message(
                        "ERR message must evaluate to Str".to_owned(),
                    ));
                };
                let code = self.eval_expression(code)?;
                if code.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message(
                        "refusing to return secret ERR code".to_owned(),
                    ));
                }
                let RuntimeData::Int(code) = code.data else {
                    return Err(RuntimeError::Message(
                        "ERR code must evaluate to Int".to_owned(),
                    ));
                };
                let code = i32::try_from(code).map_err(|_| {
                    RuntimeError::Message("ERR code must fit signed 32-bit range".to_owned())
                })?;
                Err(RuntimeError::FailedWithCode {
                    message: message.text.clone(),
                    code,
                })
            }
            StatementOp::Return(expression) => Ok(Flow::Return(self.eval_expression(expression)?)),
            StatementOp::TrainGo { .. } => Err(RuntimeError::Message("go requires a resumable train".to_owned())),
            StatementOp::Jump { target_pc } => {
                frame.pc = *target_pc;
                Ok(Flow::None)
            }
            StatementOp::JumpIfFalse {
                condition,
                target_pc,
            } => {
                if !self.eval_bool(condition)? {
                    frame.pc = *target_pc;
                }
                Ok(Flow::None)
            }
            StatementOp::ExecScopedBlock(block_id) => self.exec_scoped_block(*block_id),
            StatementOp::LoopCheck {
                condition,
                limit,
                normal_exit_pc,
                limit_exit_pc,
                else_exit_pc,
            } => {
                let op_pc = frame.pc.saturating_sub(1);
                let limit = if let Some(limit) = frame.loop_limits.get(&op_pc) {
                    *limit
                } else {
                    let value = self.eval_expression(limit)?;
                    if value.effective_protection() != ProtectionLevel::Av {
                        return Err(RuntimeError::Message("secret-dependent control flow denied".to_owned()));
                    }
                    let RuntimeData::Int(limit) = value.data else {
                        return Err(RuntimeError::Message(
                            "while limit must evaluate to Int".to_owned(),
                        ));
                    };
                    if limit < -1 {
                        return Err(RuntimeError::Message(format!(
                            "invalid loop limit `{limit}`"
                        )));
                    }
                    frame.loop_limits.insert(op_pc, limit);
                    limit
                };
                if !self.eval_bool(condition)? {
                    let entered = frame
                        .loop_iterations
                        .get(&op_pc)
                        .is_some_and(|iterations| *iterations > 0);
                    frame.loop_iterations.remove(&op_pc);
                    frame.loop_limits.remove(&op_pc);
                    frame.pc = if entered {
                        *normal_exit_pc
                    } else {
                        *else_exit_pc
                    };
                    return Ok(Flow::None);
                }
                let iterations = frame.loop_iterations.entry(op_pc).or_insert(0);
                if limit != -1 && *iterations >= limit {
                    frame.loop_iterations.remove(&op_pc);
                    frame.loop_limits.remove(&op_pc);
                    frame.pc = *limit_exit_pc;
                    return Ok(Flow::None);
                }
                *iterations += 1;
                Ok(Flow::None)
            }
            StatementOp::ExecLoopBody {
                body,
                continue_pc,
                break_pc,
            } => match self.exec_scoped_block(*body)? {
                Flow::None => Ok(Flow::None),
                Flow::Continue => {
                    frame.pc = *continue_pc;
                    Ok(Flow::None)
                }
                Flow::Break => {
                    frame.loop_iterations.remove(continue_pc);
                    frame.loop_limits.remove(continue_pc);
                    frame.pc = *break_pc;
                    Ok(Flow::None)
                }
                other => Ok(other),
            },
            StatementOp::Pick {
                value,
                item_name,
                body,
            } => {
                let value = self.eval_expression(value)?;
                let items = self.pick_items(value)?;
                for item in items {
                    match self.with_scope(|runtime| {
                        runtime.declare_vtime(item_name.clone(), item);
                        runtime.exec_active_block(*body)
                    })? {
                        Flow::None | Flow::Continue => {}
                        Flow::Break => break,
                        other => return Ok(other),
                    }
                }
                Ok(Flow::None)
            }
            StatementOp::Match {
                value,
                cases,
                default_body,
            } => {
                if let Some(body) = self.select_match_body(value, cases, *default_body)? {
                    self.exec_scoped_block(body)
                } else {
                    Ok(Flow::None)
                }
            }
            StatementOp::Break => Ok(Flow::Break),
            StatementOp::Continue => Ok(Flow::Continue),
        }
    }

    fn select_match_body(
        &mut self,
        expression: &CompiledExpression,
        cases: &[(Vec<CompiledMatchPattern>, BlockId)],
        default_body: Option<BlockId>,
    ) -> Result<Option<BlockId>, RuntimeError> {
        let value = self.eval_expression(expression)?;
        if value.effective_protection() != ProtectionLevel::Av && self.secret_visible_depth == 0 {
            return Err(RuntimeError::Message("secret-dependent control flow denied".to_owned()));
        }
        for (patterns, body) in cases {
            for pattern in patterns {
                let matched = match pattern {
                    CompiledMatchPattern::Value(pattern) => {
                        let pattern = self.eval_expression(pattern)?;
                        self.runtime_bool(self.eval_binary(value.clone(), BinaryOperator::Equal, pattern)?)?
                    }
                    CompiledMatchPattern::InclusiveRange { start, end } => {
                        let start = self.eval_expression(start)?;
                        let lower = self.eval_binary(value.clone(), BinaryOperator::GreaterEqual, start)?;
                        if !self.runtime_bool(lower)? {
                            false
                        } else {
                            let end = self.eval_expression(end)?;
                            let upper = self.eval_binary(value.clone(), BinaryOperator::LessEqual, end)?;
                            self.runtime_bool(upper)?
                        }
                    }
                };
                if matched { return Ok(Some(*body)); }
            }
        }
        Ok(default_body)
    }

    fn exec_assignment(&mut self, assignment: &CompiledAssignment) -> Result<(), RuntimeError> {
        if self.vtime_exists(&assignment.name) {
            let current = self.lookup(&assignment.name)?;
            let value = match assignment.operator {
                AssignmentOperator::Assign => self.eval_expression(&assignment.value)?,
                operator => {
                    let right = self.eval_expression(&assignment.value)?;
                    self.apply_arithmetic(current, right, operator)?
                }
            };
            self.update_vtime(&assignment.name, value);
            return Ok(());
        }

        let current = self.lookup_absolute(&assignment.name)?.current.clone();
        let value = match assignment.operator {
            AssignmentOperator::Assign => self.eval_expression(&assignment.value)?,
            operator => {
                let right = self.eval_expression(&assignment.value)?;
                self.apply_arithmetic(current, right, operator)?
            }
        };
        self.assign_existing(&assignment.name, value)
    }

    fn eval_expression(
        &mut self,
        expression: &CompiledExpression,
    ) -> Result<RuntimeValue, RuntimeError> {
        let mut stack = Vec::new();

        for op in &expression.ops {
            match op {
                ExpressionOp::PushLiteral(value) => {
                    stack.push(RuntimeValue::from_ast(value.clone()));
                }
                ExpressionOp::PushNone => stack.push(RuntimeValue::none(ProtectionLevel::Av)),
                ExpressionOp::ReadInput => stack.push(self.read_input(ProtectionLevel::Av)?),
                ExpressionOp::ReadNamedInput(name) => stack.push(self.read_named_input(name)),
                ExpressionOp::ReadSecretInput => stack.push(self.read_input(ProtectionLevel::Asv)?),
                ExpressionOp::LoadVariable(name) => stack.push(self.lookup(name)?),
                ExpressionOp::Call {
                    name,
                    arg_count,
                    arg_forms,
                } => {
                    let args = pop_stack_values(&mut stack, *arg_count)?;
                    stack.push(self.eval_call(name, args, arg_forms)?);
                }
                ExpressionOp::Index => {
                    let index = pop_stack_value(&mut stack)?;
                    let target = pop_stack_value(&mut stack)?;
                    stack.push(self.eval_index(target, index)?);
                }
                ExpressionOp::IndexNamed(name) => {
                    let target = pop_stack_value(&mut stack)?;
                    let index = if matches!(target.data, RuntimeData::Dict(_)) {
                        RuntimeValue::str(name.clone())
                    } else { self.lookup(name)? };
                    stack.push(self.eval_index(target, index)?);
                }
                ExpressionOp::Slice {
                    has_start,
                    has_end,
                    has_step,
                } => {
                    let step = pop_optional_stack_value(&mut stack, *has_step)?;
                    let end = pop_optional_stack_value(&mut stack, *has_end)?;
                    let start = pop_optional_stack_value(&mut stack, *has_start)?;
                    let target = pop_stack_value(&mut stack)?;
                    stack.push(self.eval_slice(target, start, end, step)?);
                }
                ExpressionOp::Unary(operator) => {
                    let value = pop_stack_value(&mut stack)?;
                    stack.push(self.eval_unary(*operator, value)?);
                }
                ExpressionOp::Binary(operator) => {
                    let right = pop_stack_value(&mut stack)?;
                    let left = pop_stack_value(&mut stack)?;
                    stack.push(self.eval_binary(left, *operator, right)?);
                }
                ExpressionOp::SelfCheck(name) => {
                    let Some(slot) = self.absolute.get(name) else {
                        return Err(RuntimeError::Message(format!(
                            "unknown absolute variable `{name}`"
                        )));
                    };
                    stack.push(RuntimeValue::new(
                        RuntimeData::Bool(slot.current.data == slot.initial.data),
                        variable_kind_protection(slot.kind),
                    ));
                }
                ExpressionOp::BuildList(protections) => {
                    let mut values = pop_stack_values(&mut stack, protections.len())?;
                    for (value, protection) in values.iter_mut().zip(protections) {
                        if let Some(protection) = protection {
                            if value.effective_protection() > *protection {
                                return Err(RuntimeError::Message(
                                    "refusing to downgrade list element protection".to_owned(),
                                ));
                            }
                            value.protection = *protection;
                        }
                    }
                    stack.push(RuntimeValue::list(values));
                }
            }
        }

        if stack.len() != 1 {
            return Err(RuntimeError::Message(
                "invalid compiled expression stack".to_owned(),
            ));
        }

        Ok(stack.pop().unwrap())
    }

    fn eval_for_type(
        &mut self,
        expression: &CompiledExpression,
        value_type: ValueType,
        protection: ProtectionLevel,
    ) -> Result<RuntimeValue, RuntimeError> {
        let value = self.eval_expression(expression)?;
        if value.effective_protection() > protection {
            return Err(RuntimeError::Message(
                "refusing to downgrade declaration protection".to_owned(),
            ));
        }
        if matches!(value.data, RuntimeData::None) {
            return Ok(value.with_protection(protection));
        }
        if matches!(
            expression.form,
            ExpressionForm::Input | ExpressionForm::SecretInput
        ) {
            return Ok(value.convert(value_type).with_protection(protection));
        }
        if value.matches_type(value_type) {
            Ok(value.with_protection(protection))
        } else {
            Ok(RuntimeValue::none(protection))
        }
    }
    #[inline(never)]
    fn eval_call(
        &mut self,
        name: &str,
        args: Vec<RuntimeValue>,
        arg_forms: &[ExpressionForm],
    ) -> Result<RuntimeValue, RuntimeError> {
        if let Some(value_type) = conversion_type(name) {
            let value = args[0].clone();
            return Ok(value.convert(value_type));
        }

        if name == "encode" {
            let target = runtime_str(&args[0], "encode target")?;
            if args[0].effective_protection() != ProtectionLevel::Av {
                return Err(RuntimeError::Message("encode target must be public".to_owned()));
            }
            return encode_runtime_value(&target, args[1].clone());
        }

        if let Some(function) = self
            .program
            .as_ref()
            .and_then(|program| program.functions.get(name))
            .cloned()
        {
            return self.eval_user_function(name, function, args);
        }

        self.eval_builtin_call(name, args, arg_forms)
    }

    // Keep this separate from the builtin dispatcher.  A user call can recurse,
    // while the builtin match below has a very large stack frame in debug
    // builds.  Holding that frame per recursive call used to overflow the
    // bootstrap compiler thread long before a finite APL recursion completed.
    #[inline(never)]
    fn eval_user_function(
        &mut self,
        name: &str,
        function: CompiledFunction,
        args: Vec<RuntimeValue>,
    ) -> Result<RuntimeValue, RuntimeError> {
        let error_context = match (name, args.first().map(|value| &value.data)) {
            ("vm.call_func_slot", Some(RuntimeData::Int(slot))) => {
                format!("vm.call_func_slot[{slot}]")
            }
            _ => name.to_owned(),
        };
        // User function calls are protection-polymorphic: regardless
        // of which branch produced the value, their result carries the
        // strongest protection of the supplied arguments.
        let call_protection = args
            .iter()
            .map(RuntimeValue::effective_protection)
            .max()
            .unwrap_or(ProtectionLevel::Av);
        for (index, (value, contract)) in args.iter().zip(&function.param_contracts).enumerate() {
            if let Some(value_type) = contract.value_type {
                if !matches!(value.data, RuntimeData::None) && !value.matches_type(value_type) {
                    return Err(RuntimeError::Message(format!(
                        "contract mismatch `{name}` argument {}: expected {}, got {}",
                        index + 1,
                        format!("{value_type:?}"),
                        value.data.type_name()
                    )));
                }
            }
            if let Some(protection) = contract.protection {
                if value.effective_protection() != protection {
                    return Err(RuntimeError::Message(format!(
                        "contract protection mismatch `{name}` argument {}: expected {protection}, got {}",
                        index + 1,
                        value.effective_protection()
                    )));
                }
            }
        }
        let debugging = self.debug_hook.is_some();
        if debugging {
            self.call_stack.push(error_context.clone());
        }
        let result = self.with_scope(|runtime| {
            for (param, value) in function.params.iter().zip(args) {
                runtime.declare_vtime(param.clone(), value);
            }
            match runtime.exec_active_block(function.body)? {
                Flow::Return(value) => {
                    if let Some(value_type) = function.return_contract.value_type {
                        if !matches!(value.data, RuntimeData::None) && !value.matches_type(value_type) {
                            return Err(RuntimeError::Message(format!(
                                "contract mismatch `{name}` return: expected {}, got {}",
                                format!("{value_type:?}"),
                                value.data.type_name()
                            )));
                        }
                    }
                    Ok(value.with_protection(call_protection))
                },
                Flow::None | Flow::Stop => Ok(RuntimeValue::none(call_protection)),
                Flow::Break => {
                    Err(RuntimeError::Message("break escaped function".to_owned()))
                }
                Flow::Continue => Err(RuntimeError::Message(
                    "continue escaped function".to_owned(),
                )),
            }
        });
        if debugging {
            self.call_stack.pop();
        }
        result.map_err(|error| error.in_function(&error_context))
    }

    fn decorator_begin(&mut self, args: &[RuntimeValue]) -> Result<RuntimeValue, RuntimeError> {
        let [name, values, display_name] = args else {
            return Err(RuntimeError::Message("decorator begin expects a target name, argument List, and display name".to_owned()));
        };
        let function_name = runtime_str(name, "decorator target name")?;
        let display_name = runtime_str(display_name, "decorator display name")?.to_owned();
        let RuntimeData::List(values) = &values.data else {
            return Err(RuntimeError::Message("decorator target arguments must be a List".to_owned()));
        };
        let values = values.as_ref().clone();
        let function = self.program.as_ref()
            .and_then(|program| program.functions.get(&function_name))
            .cloned()
            .ok_or_else(|| RuntimeError::Message(format!("unknown decorated function `{function_name}`")))?;
        if values.len() != function.params.len() {
            return Err(RuntimeError::Message(format!(
                "decorated function `{function_name}` expects {} arguments, got {}",
                function.params.len(), values.len()
            )));
        }
        let mut call_protection = ProtectionLevel::Av;
        for (index, (value, contract)) in values.iter().zip(&function.param_contracts).enumerate() {
            if let Some(value_type) = contract.value_type {
                if !matches!(value.data, RuntimeData::None) && !value.matches_type(value_type) {
                    return Err(RuntimeError::Message(format!(
                        "contract mismatch `{function_name}` argument {}: expected {}, got {}",
                        index + 1, format!("{value_type:?}"), value.data.type_name()
                    )));
                }
            }
            if let Some(protection) = contract.protection {
                if value.effective_protection() != protection {
                    return Err(RuntimeError::Message(format!(
                        "contract protection mismatch `{function_name}` argument {}: expected {protection}, got {}",
                        index + 1, value.effective_protection()
                    )));
                }
            }
            call_protection = call_protection.max(value.effective_protection());
        }
        let program = self.program.as_ref().expect("decorator begin has a program");
        let root = program.blocks.get(function.body)
            .ok_or_else(|| RuntimeError::Message(format!("unknown decorated function body `{}`", function.body)))?;
        let local_absolute_names = decorator_local_absolute_names(program, function.body);
        let outer_scope_count = self.scopes.len();
        let mut scopes = self.scopes.clone();
        let mut parameters = HashMap::new();
        for (param, value) in function.params.iter().zip(values) {
            parameters.insert(param.clone(), value);
        }
        scopes.push(parameters);
        let id = self.next_decorator_run;
        self.next_decorator_run = self.next_decorator_run.checked_add(1)
            .ok_or_else(|| RuntimeError::Message("decorator state ID overflow".to_owned()))?;
        let run = DecoratorStepRun {
            function_name,
            display_name,
            function: function.clone(),
            call_protection,
            frames: vec![DecoratorStepFrame {
                block: BlockFrame {
                    block_id: function.body,
                    pc: root.start,
                    loop_iterations: HashMap::new(),
                    loop_limits: HashMap::new(),
                },
                kind: DecoratorStepFrameKind::Root,
            }],
            scopes,
            outer_scope_count,
            absolute: self.absolute.clone(),
            lists: self.lists.clone(),
            local_absolute_names,
            result: None,
            finished: false,
            pending_call_pc: None,
            pending_call_names: Vec::new(),
            pending_call_index: 0,
            depth: self.decorator_runs.len(),
        };
        self.decorator_runs.insert(id, run);
        Ok(RuntimeValue::new(RuntimeData::Int(id), ProtectionLevel::Av))
    }

    fn decorator_step(&mut self, id: i64) -> Result<RuntimeValue, RuntimeError> {
        let mut run = self.decorator_runs.remove(&id)
            .ok_or_else(|| RuntimeError::Message(format!("unknown or closed decorator state `{id}`")))?;
        if run.finished {
            let event = self.decorator_event(&run, "done", &run.function_name, run.result.clone());
            self.decorator_runs.insert(id, run);
            return Ok(event);
        }

        let mut caller_scopes = std::mem::replace(&mut self.scopes, run.scopes.clone());
        let mut caller_absolute = std::mem::replace(&mut self.absolute, run.absolute.clone());
        let mut caller_lists = std::mem::replace(&mut self.lists, run.lists.clone());
        for (name, value) in &caller_absolute {
            if !run.local_absolute_names.contains(name) {
                run.absolute.insert(name.clone(), value.clone());
            }
        }
        for (name, value) in &caller_lists {
            self.lists.insert(name.clone(), value.clone());
        }

        let event_result = self.decorator_advance(&mut run);
        run.scopes = std::mem::replace(&mut self.scopes, Vec::new());
        run.absolute = std::mem::replace(&mut self.absolute, HashMap::new());
        run.lists = std::mem::replace(&mut self.lists, HashMap::new());

        for (name, value) in &run.absolute {
            if !run.local_absolute_names.contains(name) {
                caller_absolute.insert(name.clone(), value.clone());
            }
        }
        for (name, value) in &run.lists {
            caller_lists.insert(name.clone(), value.clone());
        }
        for index in 0..run.outer_scope_count.min(run.scopes.len()).min(caller_scopes.len()) {
            let target_scope = &run.scopes[index];
            let outer_scope = &mut caller_scopes[index];
            for (name, value) in target_scope {
                if outer_scope.contains_key(name) {
                    outer_scope.insert(name.clone(), value.clone());
                }
            }
        }
        self.scopes = caller_scopes;
        self.absolute = caller_absolute;
        self.lists = caller_lists;
        self.decorator_runs.insert(id, run);
        event_result
    }

    fn decorator_advance(&mut self, run: &mut DecoratorStepRun) -> Result<RuntimeValue, RuntimeError> {
        loop {
            let frame_index = run.frames.len().checked_sub(1)
                .ok_or_else(|| RuntimeError::Message("decorator lost its continuation".to_owned()))?;
            let next = self.next_statement_op(&mut run.frames[frame_index].block)?;
            let Some((pc, op)) = next else {
                let frame = run.frames.pop().expect("active decorator has a frame");
                match frame.kind {
                    DecoratorStepFrameKind::Root => {
                        run.result = Some(RuntimeValue::none(run.call_protection));
                        run.finished = true;
                        return Ok(self.decorator_event(run, "done", &run.function_name, run.result.clone()));
                    }
                    DecoratorStepFrameKind::Scoped => { self.scopes.pop(); }
                    DecoratorStepFrameKind::Loop { continue_pc, .. } => {
                        self.scopes.pop();
                        run.frames.last_mut().expect("loop has parent").block.pc = continue_pc;
                    }
                    DecoratorStepFrameKind::Pick { items, next, item_name, body } => {
                        self.scopes.pop();
                        if next < items.len() {
                            let block_start = self.program.as_ref().expect("decorator has program").blocks.get(body)
                                .ok_or_else(|| RuntimeError::Message(format!("unknown decorator block `{body}`")))?.start;
                            let item = items[next].clone();
                            let parent = run.frames.last().expect("pick has parent").block.clone();
                            run.frames.push(DecoratorStepFrame {
                                block: BlockFrame { block_id: body, pc: block_start, loop_iterations: parent.loop_iterations, loop_limits: parent.loop_limits },
                                kind: DecoratorStepFrameKind::Pick { items, next: next + 1, item_name: item_name.clone(), body },
                            });
                            self.scopes.push(HashMap::new());
                            self.declare_vtime(item_name.clone(), item);
                            return Ok(self.decorator_event(run, "pick", &item_name, None));
                        }
                    }
                }
                continue;
            };

            if let StatementOp::Jump { target_pc } = &op {
                run.frames[frame_index].block.pc = *target_pc;
                continue;
            }

            let calls = decorator_statement_calls(&op);
            if !calls.is_empty() {
                if run.pending_call_pc != Some(pc) {
                    run.pending_call_pc = Some(pc);
                    run.pending_call_names = calls;
                    run.pending_call_index = 0;
                }
                if run.pending_call_index < run.pending_call_names.len() {
                    let name = run.pending_call_names[run.pending_call_index].clone();
                    run.pending_call_index += 1;
                    run.frames[frame_index].block.pc = pc;
                    return Ok(self.decorator_event(run, "call", &name, None));
                }
            }
            run.pending_call_pc = None;
            run.pending_call_names.clear();
            run.pending_call_index = 0;

            match op {
                StatementOp::ExecScopedBlock(body) => {
                    let block = self.program.as_ref().expect("decorator has program").blocks.get(body)
                        .ok_or_else(|| RuntimeError::Message(format!("unknown decorator block `{body}`")))?;
                    self.scopes.push(HashMap::new());
                    run.frames.push(DecoratorStepFrame {
                        block: BlockFrame { block_id: body, pc: block.start, loop_iterations: HashMap::new(), loop_limits: HashMap::new() },
                        kind: DecoratorStepFrameKind::Scoped,
                    });
                    continue;
                }
                StatementOp::ExecLoopBody { body, continue_pc, break_pc } => {
                    let block = self.program.as_ref().expect("decorator has program").blocks.get(body)
                        .ok_or_else(|| RuntimeError::Message(format!("unknown decorator loop block `{body}`")))?;
                    self.scopes.push(HashMap::new());
                    run.frames.push(DecoratorStepFrame {
                        block: BlockFrame { block_id: body, pc: block.start, loop_iterations: HashMap::new(), loop_limits: HashMap::new() },
                        kind: DecoratorStepFrameKind::Loop { continue_pc, break_pc },
                    });
                    continue;
                }
                StatementOp::Pick { value, item_name, body } => {
                    let value = self.eval_expression(&value)?;
                    let items = self.pick_items(value)?;
                    if let Some(item) = items.first().cloned() {
                        let block_start = self.program.as_ref().expect("decorator has program").blocks.get(body)
                            .ok_or_else(|| RuntimeError::Message(format!("unknown decorator pick block `{body}`")))?.start;
                        self.scopes.push(HashMap::new());
                        self.declare_vtime(item_name.clone(), item);
                        run.frames.push(DecoratorStepFrame {
                            block: BlockFrame { block_id: body, pc: block_start, loop_iterations: HashMap::new(), loop_limits: HashMap::new() },
                            kind: DecoratorStepFrameKind::Pick { items, next: 1, item_name: item_name.clone(), body },
                        });
                    }
                    return Ok(self.decorator_event(run, "pick", &item_name, None));
                }
                StatementOp::Match { value, cases, default_body } => {
                    let selected = self.select_match_body(&value, &cases, default_body)?;
                    if let Some(body) = selected {
                        let block = self.program.as_ref().expect("decorator has program").blocks.get(body)
                            .ok_or_else(|| RuntimeError::Message(format!("unknown decorator match block `{body}`")))?;
                        self.scopes.push(HashMap::new());
                        run.frames.push(DecoratorStepFrame {
                            block: BlockFrame { block_id: body, pc: block.start, loop_iterations: HashMap::new(), loop_limits: HashMap::new() },
                            kind: DecoratorStepFrameKind::Scoped,
                        });
                    }
                    return Ok(self.decorator_event(run, "match", &run.function_name, None));
                }
                StatementOp::JumpIfFalse { .. } => {
                    self.exec_statement_op(&mut run.frames[frame_index].block, &op)?;
                    return Ok(self.decorator_event(run, "if", &run.function_name, None));
                }
                StatementOp::LoopCheck { .. } => {
                    self.exec_statement_op(&mut run.frames[frame_index].block, &op)?;
                    return Ok(self.decorator_event(run, "while", &run.function_name, None));
                }
                StatementOp::Break | StatementOp::Continue => {
                    let flow = self.exec_statement_op(&mut run.frames[frame_index].block, &op)?;
                    self.decorator_unwind_loop(run, flow)?;
                    return Ok(self.decorator_event(run, "control", &run.function_name, None));
                }
                _ => {
                    let kind = if matches!(op, StatementOp::Return(_)) { "return" } else { "statement" };
                    match self.exec_statement_op(&mut run.frames[frame_index].block, &op)? {
                        Flow::None => {
                            if self.stopped {
                                run.finished = true;
                                run.result = Some(RuntimeValue::none(run.call_protection));
                                return Ok(self.decorator_event(run, "stop", &run.function_name, run.result.clone()));
                            }
                            return Ok(self.decorator_event(run, kind, &run.function_name, None));
                        }
                        Flow::Return(value) => {
                            if let Some(value_type) = run.function.return_contract.value_type {
                                if !matches!(value.data, RuntimeData::None) && !value.matches_type(value_type) {
                                    return Err(RuntimeError::Message(format!(
                                        "contract mismatch `{}` return: expected {}, got {}",
                                        run.function_name, format!("{value_type:?}"), value.data.type_name()
                                    )));
                                }
                            }
                            run.result = Some(value.with_protection(run.call_protection));
                            run.finished = true;
                            return Ok(self.decorator_event(run, "return", &run.function_name, run.result.clone()));
                        }
                        Flow::Stop => {
                            run.result = Some(RuntimeValue::none(run.call_protection));
                            run.finished = true;
                            return Ok(self.decorator_event(run, "stop", &run.function_name, run.result.clone()));
                        }
                        Flow::Break | Flow::Continue => unreachable!("loop control is handled above"),
                    }
                }
            }
        }
    }

    fn decorator_unwind_loop(&mut self, run: &mut DecoratorStepRun, flow: Flow) -> Result<(), RuntimeError> {
        let is_break = matches!(flow, Flow::Break);
        if !is_break && !matches!(flow, Flow::Continue) {
            return Err(RuntimeError::Message("invalid decorator loop control".to_owned()));
        }
        loop {
            let frame = run.frames.pop().ok_or_else(|| RuntimeError::Message("break/continue outside loop".to_owned()))?;
            match frame.kind {
                DecoratorStepFrameKind::Root => return Err(RuntimeError::Message("break/continue outside loop".to_owned())),
                DecoratorStepFrameKind::Scoped => { self.scopes.pop(); }
                DecoratorStepFrameKind::Loop { continue_pc, break_pc } => {
                    self.scopes.pop();
                    let parent = run.frames.last_mut().expect("loop has parent");
                    parent.block.pc = if is_break { break_pc } else { continue_pc };
                    return Ok(());
                }
                DecoratorStepFrameKind::Pick { items, next, item_name, body } => {
                    self.scopes.pop();
                    if is_break { return Ok(()); }
                    if next >= items.len() { return Ok(()); }
                    let block = self.program.as_ref().expect("decorator has program").blocks.get(body)
                        .ok_or_else(|| RuntimeError::Message(format!("unknown decorator pick block `{body}`")))?;
                    let item = items[next].clone();
                    let parent = run.frames.last().expect("pick has parent").block.clone();
                    run.frames.push(DecoratorStepFrame {
                        block: BlockFrame { block_id: body, pc: block.start, loop_iterations: parent.loop_iterations, loop_limits: parent.loop_limits },
                        kind: DecoratorStepFrameKind::Pick { items, next: next + 1, item_name: item_name.clone(), body },
                    });
                    self.scopes.push(HashMap::new());
                    self.declare_vtime(item_name, item);
                    return Ok(());
                }
            }
        }
    }

    fn decorator_event(
        &self,
        run: &DecoratorStepRun,
        kind: &str,
        name: &str,
        _value: Option<RuntimeValue>,
    ) -> RuntimeValue {
        let mut entries = HashMap::new();
        let mut insert = |key: &str, value: RuntimeValue, value_type: ValueType| {
            let protection = value.effective_protection();
            entries.insert(DictionaryKey::Text(key.to_owned()), RuntimeDictionaryEntry {
                value_type,
                protection,
                values: vec![value],
                depth: 0,
            });
        };
        let protection = _value
            .as_ref()
            .map(RuntimeValue::effective_protection)
            .unwrap_or(ProtectionLevel::Av)
            .max(run.call_protection);
        insert("kind", RuntimeValue::str(kind.to_owned()).with_protection(protection), ValueType::Str);
        let visible_name = if name == run.function_name { &run.display_name } else { name };
        insert("name", RuntimeValue::str(visible_name.to_owned()).with_protection(protection), ValueType::Str);
        insert("depth", RuntimeValue::new(RuntimeData::Int(run.depth as i64), protection), ValueType::Int);
        RuntimeValue::new(RuntimeData::Dict(Arc::new(RuntimeDictionary { entries, depth: 0 })), protection)
    }

    #[inline(never)]
    fn eval_builtin_call(
        &mut self,
        name: &str,
        args: Vec<RuntimeValue>,
        arg_forms: &[ExpressionForm],
    ) -> Result<RuntimeValue, RuntimeError> {
        match name {
            "__decorator_begin" => return self.decorator_begin(&args),
            "__decorator_step" => {
                let [id] = args.as_slice() else {
                    return Err(RuntimeError::Message("decorator step expects one state ID".to_owned()));
                };
                return self.decorator_step(runtime_int(id, "decorator state ID")?);
            }
            "__decorator_done" => {
                let [id] = args.as_slice() else {
                    return Err(RuntimeError::Message("decorator done expects one state ID".to_owned()));
                };
                let id = runtime_int(id, "decorator state ID")?;
                let done = self.decorator_runs.get(&id).is_some_and(|run| run.finished);
                return Ok(RuntimeValue::new(RuntimeData::Bool(done), ProtectionLevel::Av));
            }
            "__decorator_result" => {
                let [id, _, _] = args.as_slice() else {
                    return Err(RuntimeError::Message("decorator result expects a state ID, return type, and argument List".to_owned()));
                };
                let id = runtime_int(id, "decorator state ID")?;
                return Ok(self.decorator_runs.get(&id)
                    .and_then(|run| run.result.clone())
                    .unwrap_or_else(|| RuntimeValue::none(ProtectionLevel::Av)));
            }
            "__decorator_end" => {
                let [id] = args.as_slice() else {
                    return Err(RuntimeError::Message("decorator end expects one state ID".to_owned()));
                };
                let id = runtime_int(id, "decorator state ID")?;
                self.decorator_runs.remove(&id);
                return Ok(RuntimeValue::none(ProtectionLevel::Av));
            }
            "secret.READ_VISIBLE_FLAG" | "secret.READ_VISIBLE_INT" => {
                let [ExpressionForm::Variable(source)] = arg_forms else {
                    return Err(RuntimeError::Message(
                        "visible projection reader expects one named ASV variable".to_owned(),
                    ));
                };
                if args.len() != 1 {
                    return Err(RuntimeError::Message(
                        "visible projection reader expects one argument".to_owned(),
                    ));
                }
                if name == "secret.READ_VISIBLE_INT" {
                    self.read_visible_int(source)
                } else {
                    self.read_visible_flag(source)
                }
            }
            "secret.SET_VISIBLE_NONE" => {
                let [ExpressionForm::Variable(source)] = arg_forms else {
                    return Err(RuntimeError::Message(
                        "secret::SET_VISIBLE_NONE expects one named ASV variable".to_owned(),
                    ));
                };
                if args.len() != 1 {
                    return Err(RuntimeError::Message(
                        "secret::SET_VISIBLE_NONE expects one argument".to_owned(),
                    ));
                }
                self.clear_visible_flag(source)?;
                Ok(RuntimeValue::new(RuntimeData::Bool(true), ProtectionLevel::Av))
            }
            "threads.spawn" => {
                if self.train_context.is_none() {
                    return Err(RuntimeError::Message("threads::spawn requires an admitted train".to_owned()));
                }
                let [target] = args.as_slice() else {
                    return Err(RuntimeError::Message("threads::spawn expects one thread name".to_owned()));
                };
                if target.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("threads::spawn name must be public".to_owned()));
                }
                let name = runtime_str(target, "threads::spawn name")?;
                let handle = NEXT_TRAIN_HANDLE.fetch_update(
                    Ordering::Relaxed, Ordering::Relaxed, |next| next.checked_add(1),
                ).map_err(|_| RuntimeError::Message("train ID space exhausted".to_owned()))?;
                self.train_spawns.push((name, handle));
                Ok(RuntimeValue::new(RuntimeData::Int(handle), ProtectionLevel::Av))
            }
            "threads.join" => {
                if self.train_context.is_none() {
                    return Err(RuntimeError::Message("threads::join requires an admitted train".to_owned()));
                }
                let [target] = args.as_slice() else {
                    return Err(RuntimeError::Message("threads::join expects one train ID".to_owned()));
                };
                if target.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("threads::join ID must be public".to_owned()));
                }
                let target = runtime_int(target, "threads::join ID")?;
                if target < 1 {
                    return Err(RuntimeError::Message("threads::join ID must be positive".to_owned()));
                }
                if self.train_join.replace(target).is_some() {
                    return Err(RuntimeError::Message("only one threads::join may suspend at a time".to_owned()));
                }
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "threads.status" => {
                if self.train_context.is_none() {
                    return Err(RuntimeError::Message("threads::status requires an admitted train".to_owned()));
                }
                let [target] = args.as_slice() else {
                    return Err(RuntimeError::Message("threads::status expects one train ID".to_owned()));
                };
                if target.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("threads::status ID must be public".to_owned()));
                }
                let target = runtime_int(target, "threads::status ID")?;
                let status = self.train_joined_status.get(&target).ok_or_else(||
                    RuntimeError::Message(format!("threads::status requires a completed join for ID `{target}`")))?;
                let name = match status {
                    TrainState::Finished => "finished",
                    TrainState::Cancelled => "cancelled",
                    _ => return Err(RuntimeError::Message("joined train is not terminal".to_owned())),
                };
                Ok(RuntimeValue::str(name.to_owned()))
            }
            "threads.cancel" => {
                if self.train_context.is_none() {
                    return Err(RuntimeError::Message("threads::cancel requires an admitted train".to_owned()));
                }
                let [target] = args.as_slice() else {
                    return Err(RuntimeError::Message("threads::cancel expects one train ID".to_owned()));
                };
                if target.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("threads::cancel ID must be public".to_owned()));
                }
                let target = runtime_int(target, "threads::cancel ID")?;
                if target < 1 {
                    return Err(RuntimeError::Message("threads::cancel ID must be positive".to_owned()));
                }
                self.train_cancels.push(target);
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "threads.recover" => {
                if self.train_context.is_none() {
                    return Err(RuntimeError::Message("threads::recover requires an admitted train".to_owned()));
                }
                let [target, source, _] = args.as_slice() else {
                    return Err(RuntimeError::Message("threads::recover expects train ID, source name, and station slot".to_owned()));
                };
                let [_, _, ExpressionForm::Variable(destination)] = arg_forms else {
                    return Err(RuntimeError::Message("threads::recover requires a named station destination".to_owned()));
                };
                if target.effective_protection() != ProtectionLevel::Av || source.effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("threads::recover ID and source name must be public".to_owned()));
                }
                let target = runtime_int(target, "threads::recover ID")?;
                if target < 1 {
                    return Err(RuntimeError::Message("threads::recover ID must be positive".to_owned()));
                }
                let source = runtime_str(source, "threads::recover source name")?;
                if self.train_recover.replace((target, source, destination.clone())).is_some() {
                    return Err(RuntimeError::Message("only one threads::recover may suspend at a time".to_owned()));
                }
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "threads.clear" => {
                let [ExpressionForm::Variable(target)] = arg_forms else {
                    return Err(RuntimeError::Message("threads::clear expects one named slot".to_owned()));
                };
                self.train_clear_slot(target)?;
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "threads.take" | "threads.put" => {
                let [ExpressionForm::Variable(first), ExpressionForm::Variable(second)] = arg_forms else {
                    return Err(RuntimeError::Message(format!("{name} expects two named slots")));
                };
                let (source, destination) = if name == "threads.take" {
                    (second.as_str(), first.as_str())
                } else {
                    (first.as_str(), second.as_str())
                };
                self.train_move_slot(source, destination, name == "threads.take")?;
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "threads.copy" => {
                let [ExpressionForm::Variable(destination), ExpressionForm::Variable(source)] = arg_forms else {
                    return Err(RuntimeError::Message("threads::copy expects two named slots".to_owned()));
                };
                self.train_copy_slot(source, destination)?;
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "threads.snapshot" => {
                let [ExpressionForm::Variable(source), ExpressionForm::Variable(destination)] = arg_forms else {
                    return Err(RuntimeError::Message("threads::snapshot expects two named slots".to_owned()));
                };
                self.train_snapshot_slot(source, destination)?;
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "windows_available" => Ok(RuntimeValue::new(
                RuntimeData::Bool(self.windows.available()),
                ProtectionLevel::Av,
            )),
            "sys_cwd" => Ok(RuntimeValue::str(
                env::current_dir()
                    .map_err(|error| RuntimeError::Message(format!("sys::cwd failed: {error}")))?
                    .to_string_lossy()
                    .into_owned(),
            )),
            "sys_env" => {
                if args[0].protection != ProtectionLevel::Av {
                    return Err(RuntimeError::Message(
                        "refusing secret environment variable name".to_owned(),
                    ));
                }
                let name = runtime_str(&args[0], "sys::env name")?;
                Ok(env::var(name)
                    .map(RuntimeValue::str)
                    .unwrap_or_else(|_| RuntimeValue::none(ProtectionLevel::Av)))
            }
            "sys_os" => Ok(RuntimeValue::str(env::consts::OS.to_owned())),
            "sys_arch" => Ok(RuntimeValue::str(env::consts::ARCH.to_owned())),
            "sys_cpu_count" => Ok(RuntimeValue::new(
                RuntimeData::Int(
                    std::thread::available_parallelism()
                        .map(|value| value.get() as i64)
                        .unwrap_or(1),
                ),
                ProtectionLevel::Av,
            )),
            "sys_pid" => Ok(RuntimeValue::new(
                RuntimeData::Int(std::process::id() as i64),
                ProtectionLevel::Av,
            )),
            "sys_hostname" => Ok(RuntimeValue::str(runtime_hostname())),
            "sys_executable" => Ok(RuntimeValue::str(
                env::current_exe()
                    .map_err(|error| RuntimeError::Message(format!("sys::executable failed: {error}")))?
                    .to_string_lossy()
                    .into_owned(),
            )),
            "sys_temp_dir" => Ok(RuntimeValue::str(
                env::temp_dir().to_string_lossy().into_owned(),
            )),
            "sys_path_separator" => Ok(RuntimeValue::str(std::path::MAIN_SEPARATOR.to_string())),
            "windows_load_library" => {
                let name = runtime_str(&args[0], "windows::load_library name")?;
                let library = self
                    .windows
                    .load_library(&name)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(library),
                    ProtectionLevel::Av,
                ))
            }
            "windows_get_procedure" => {
                let library = runtime_int(&args[0], "windows::get_procedure library")?;
                let name = runtime_str(&args[1], "windows::get_procedure name")?;
                let argument_types =
                    runtime_string_list(&args[2], "windows::get_procedure argument types")?;
                let result_type = runtime_str(&args[3], "windows::get_procedure result type")?;
                let address = self
                    .windows
                    .procedure_address(library, &name)
                    .map_err(RuntimeError::Message)?;
                let descriptor = self
                    .raw_memory
                    .load(
                        address,
                        1,
                        "rx",
                        Some(AbiSignature {
                            convention: if cfg!(windows) {
                                "win64".to_owned()
                            } else {
                                "sysv64".to_owned()
                            },
                            argument_types,
                            result_type,
                        }),
                    )
                    .map_err(RuntimeError::Message)?;
                self.windows
                    .attach_procedure(library, descriptor.id)
                    .map_err(RuntimeError::Message)?;
                Ok(runtime_descriptor(descriptor))
            }
            "windows_create_callback" => {
                let kind = runtime_str(&args[0], "windows::create_callback kind")?;
                let result = runtime_int(&args[1], "windows::create_callback result")?;
                let registration = self
                    .windows
                    .create_callback(&kind, result)
                    .map_err(RuntimeError::Message)?;
                let descriptor = match self.raw_memory.register_runtime(
                    registration.address,
                    1,
                    "rx",
                    Some(AbiSignature {
                        convention: "win64".to_owned(),
                        argument_types: registration.argument_types,
                        result_type: registration.result_type,
                    }),
                ) {
                    Ok(descriptor) => descriptor,
                    Err(error) => {
                        self.windows.discard_callback(registration.identity);
                        return Err(RuntimeError::Message(error));
                    }
                };
                if let Err(error) = self
                    .windows
                    .attach_callback(registration.identity, descriptor.id)
                {
                    let _ = self.raw_memory.release_runtime(descriptor.id);
                    self.windows.discard_callback(registration.identity);
                    return Err(RuntimeError::Message(error));
                }
                Ok(runtime_descriptor(descriptor))
            }
            "windows_next_callback" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                if self.raw_memory.state(id).map_err(RuntimeError::Message)? != RawMemoryState::Live
                {
                    return Err(RuntimeError::Message(format!(
                        "Windows callback pointer `{id}` is not live"
                    )));
                }
                Ok(
                    match self
                        .windows
                        .next_callback(id)
                        .map_err(RuntimeError::Message)?
                    {
                        Some(arguments) => RuntimeValue::list(
                            arguments
                                .into_iter()
                                .map(|value| {
                                    RuntimeValue::new(RuntimeData::Int(value), ProtectionLevel::Av)
                                })
                                .collect(),
                        ),
                        None => RuntimeValue::none(ProtectionLevel::Av),
                    },
                )
            }
            "windows_destroy_callback" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                self.windows
                    .callback_identity(id)
                    .map_err(RuntimeError::Message)?;
                self.raw_memory
                    .release_runtime(id)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(
                        self.windows
                            .destroy_callback(id)
                            .map_err(RuntimeError::Message)?,
                    ),
                    ProtectionLevel::Av,
                ))
            }
            "windows_call" => {
                if args[0].effective_protection() != ProtectionLevel::Av
                    || args[1].effective_protection() != ProtectionLevel::Av
                {
                    return Err(RuntimeError::Message(
                        "refusing secret foreign-function call".to_owned(),
                    ));
                }
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                let result_type = self
                    .raw_memory
                    .abi_signature(id)
                    .map_err(RuntimeError::Message)?
                    .result_type
                    .clone();
                let call_args = runtime_windows_call_arguments(&self.raw_memory, id, &args[1])?;
                let value = self
                    .raw_memory
                    .call(id, &call_args)
                    .map_err(RuntimeError::Message)?;
                if result_type == "Ptr" && value != 0 {
                    let descriptor = self
                        .raw_memory
                        .register_runtime_handle(value)
                        .map_err(RuntimeError::Message)?;
                    return Ok(runtime_descriptor(descriptor));
                }
                Ok(RuntimeValue::new(
                    RuntimeData::Int(value),
                    ProtectionLevel::Av,
                ))
            }
            "windows_retire_handle" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                self.raw_memory
                    .release_runtime_handle(id)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "windows_adopt_handle" => {
                if args[0].protection != ProtectionLevel::Av {
                    return Err(RuntimeError::Message(
                        "refusing secret Windows handle adoption".to_owned(),
                    ));
                }
                let raw = runtime_int(&args[0], "windows::adopt_handle value")?;
                let descriptor = self
                    .raw_memory
                    .register_runtime_handle(raw)
                    .map_err(RuntimeError::Message)?;
                Ok(runtime_descriptor(descriptor))
            }
            "windows_close_library" => {
                let library = runtime_int(&args[0], "windows::close_library library")?;
                let pointers = self
                    .windows
                    .close_library(library)
                    .map_err(RuntimeError::Message)?;
                for pointer in pointers {
                    if self
                        .raw_memory
                        .state(pointer)
                        .map_err(RuntimeError::Message)?
                        == RawMemoryState::Live
                    {
                        self.raw_memory
                            .mark(pointer)
                            .map_err(RuntimeError::Message)?;
                    }
                }
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "windows_last_error" => Ok(RuntimeValue::new(
                RuntimeData::Int(apl_windows::last_error()),
                ProtectionLevel::Av,
            )),
            "windows_utf16" => {
                let value = runtime_str(&args[0], "windows::utf16 value")?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bytes(apl_windows::utf16_bytes(&value)),
                    args[0].protection,
                ))
            }
            "windows_message_box" => {
                let text = runtime_str(&args[0], "windows::message_box text")?;
                let caption = runtime_str(&args[1], "windows::message_box caption")?;
                let kind = runtime_int(&args[2], "windows::message_box kind")?;
                let result = apl_windows::message_box(&text, &caption, kind)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_create_window" => {
                let title = runtime_str(&args[0], "windows::create_window title")?;
                let width = runtime_int(&args[1], "windows::create_window width")?;
                let height = runtime_int(&args[2], "windows::create_window height")?;
                let window = self
                    .windows
                    .create_window(&title, width, height)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(window),
                    ProtectionLevel::Av,
                ))
            }
            "windows_create_window_configured" => {
                let title = runtime_str(&args[0], "windows::create_window_configured title")?;
                let window = self
                    .windows
                    .create_window_configured(
                        &title,
                        runtime_int(&args[1], "windows::create_window_configured width")?,
                        runtime_int(&args[2], "windows::create_window_configured height")?,
                        runtime_int(&args[3], "windows::create_window_configured x")?,
                        runtime_int(&args[4], "windows::create_window_configured y")?,
                        runtime_int(&args[5], "windows::create_window_configured style")?,
                        runtime_int(&args[6], "windows::create_window_configured extended_style")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(window),
                    ProtectionLevel::Av,
                ))
            }
            "windows_load_icon" => {
                let path = runtime_str(&args[0], "windows::load_icon path")?;
                let icon = self
                    .windows
                    .load_icon(
                        &path,
                        runtime_int(&args[1], "windows::load_icon width")?,
                        runtime_int(&args[2], "windows::load_icon height")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(icon),
                    ProtectionLevel::Av,
                ))
            }
            "windows_load_resource_icon" => {
                let icon = self
                    .windows
                    .load_resource_icon(
                        runtime_int(&args[0], "windows::load_resource_icon resource")?,
                        runtime_int(&args[1], "windows::load_resource_icon width")?,
                        runtime_int(&args[2], "windows::load_resource_icon height")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(icon),
                    ProtectionLevel::Av,
                ))
            }
            "windows_create_accelerators" => {
                let entries = runtime_accelerator_entries(&args[0])?;
                let accelerators = self
                    .windows
                    .create_accelerators(&entries)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(accelerators),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_accelerators" => {
                let changed = self
                    .windows
                    .set_accelerators(
                        runtime_int(&args[0], "windows::set_accelerators window")?,
                        runtime_int(&args[1], "windows::set_accelerators table")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_destroy_accelerators" => {
                let destroyed = self
                    .windows
                    .destroy_accelerators(runtime_int(
                        &args[0],
                        "windows::destroy_accelerators table",
                    )?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(destroyed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_window_icon" => {
                let changed = self
                    .windows
                    .set_window_icon(
                        runtime_int(&args[0], "windows::set_window_icon window")?,
                        runtime_int(&args[1], "windows::set_window_icon icon")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_deferred_close" => {
                let changed = self
                    .windows
                    .set_deferred_close(
                        runtime_int(&args[0], "windows::set_deferred_close window")?,
                        runtime_bool_value(&args[1], "windows::set_deferred_close enabled")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_timer" => {
                let changed = self
                    .windows
                    .set_timer(
                        runtime_int(&args[0], "windows::set_timer window")?,
                        runtime_int(&args[1], "windows::set_timer timer_id")?,
                        runtime_int(&args[2], "windows::set_timer interval_ms")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_kill_timer" => {
                let changed = self
                    .windows
                    .kill_timer(
                        runtime_int(&args[0], "windows::kill_timer window")?,
                        runtime_int(&args[1], "windows::kill_timer timer_id")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_enable_window" => {
                let changed = self
                    .windows
                    .enable_window(
                        runtime_int(&args[0], "windows::enable_window window")?,
                        runtime_bool_value(&args[1], "windows::enable_window enabled")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_invalidate_window" => {
                let changed = self
                    .windows
                    .invalidate_window(
                        runtime_int(&args[0], "windows::invalidate_window window")?,
                        runtime_bool_value(&args[1], "windows::invalidate_window erase")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_client_size" => {
                let (width, height) = self
                    .windows
                    .client_size(runtime_int(&args[0], "windows::client_size window")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::list(vec![
                    RuntimeValue::new(RuntimeData::Int(width), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(height), ProtectionLevel::Av),
                ]))
            }
            "windows_set_minimum_size" => {
                let changed = self
                    .windows
                    .set_minimum_size(
                        runtime_int(&args[0], "windows::set_minimum_size window")?,
                        runtime_int(&args[1], "windows::set_minimum_size width")?,
                        runtime_int(&args[2], "windows::set_minimum_size height")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_destroy_icon" => {
                let destroyed = self
                    .windows
                    .destroy_icon(runtime_int(&args[0], "windows::destroy_icon icon")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(destroyed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_create_menu" => {
                let popup = runtime_bool_value(&args[0], "windows::create_menu popup")?;
                let menu = self
                    .windows
                    .create_menu(popup)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(menu),
                    ProtectionLevel::Av,
                ))
            }
            "windows_append_menu_item" => {
                let appended = self
                    .windows
                    .append_menu_item(
                        runtime_int(&args[0], "windows::append_menu_item menu")?,
                        runtime_int(&args[1], "windows::append_menu_item command id")?,
                        &runtime_str(&args[2], "windows::append_menu_item text")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(appended),
                    ProtectionLevel::Av,
                ))
            }
            "windows_append_submenu" => {
                let appended = self
                    .windows
                    .append_submenu(
                        runtime_int(&args[0], "windows::append_submenu menu")?,
                        runtime_int(&args[1], "windows::append_submenu submenu")?,
                        &runtime_str(&args[2], "windows::append_submenu text")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(appended),
                    ProtectionLevel::Av,
                ))
            }
            "windows_append_menu_separator" => {
                let appended = self
                    .windows
                    .append_menu_separator(runtime_int(
                        &args[0],
                        "windows::append_menu_separator menu",
                    )?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(appended),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_menu" => {
                let changed = self
                    .windows
                    .set_menu(
                        runtime_int(&args[0], "windows::set_menu window")?,
                        runtime_int(&args[1], "windows::set_menu menu")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_menu_item_enabled" => {
                let changed = self
                    .windows
                    .set_menu_item_enabled(
                        runtime_int(&args[0], "windows::set_menu_item_enabled menu")?,
                        runtime_int(&args[1], "windows::set_menu_item_enabled command id")?,
                        runtime_bool_value(&args[2], "windows::set_menu_item_enabled enabled")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_menu_item_checked" => {
                let changed = self
                    .windows
                    .set_menu_item_checked(
                        runtime_int(&args[0], "windows::set_menu_item_checked menu")?,
                        runtime_int(&args[1], "windows::set_menu_item_checked command id")?,
                        runtime_bool_value(&args[2], "windows::set_menu_item_checked checked")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_destroy_menu" => {
                let destroyed = self
                    .windows
                    .destroy_menu(runtime_int(&args[0], "windows::destroy_menu menu")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(destroyed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_show_window" => {
                let window = runtime_int(&args[0], "windows::show_window window")?;
                let shown = self
                    .windows
                    .show_window(window)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(shown),
                    ProtectionLevel::Av,
                ))
            }
            "windows_destroy_window" => {
                let window = runtime_int(&args[0], "windows::destroy_window window")?;
                let destroyed = self
                    .windows
                    .destroy_window(window)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(destroyed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_run_message_loop" => {
                let result = self
                    .windows
                    .run_message_loop()
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_pump_messages" => {
                let running = self
                    .windows
                    .pump_messages()
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(running),
                    ProtectionLevel::Av,
                ))
            }
            "windows_next_event" => Ok(match self.windows.next_event() {
                Some(event) => RuntimeValue::list(vec![
                    RuntimeValue::new(RuntimeData::Int(event.window), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(event.message), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(event.wparam), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(event.lparam), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(event.source), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(event.code), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(event.control_id), ProtectionLevel::Av),
                ]),
                None => RuntimeValue::none(ProtectionLevel::Av),
            }),
            "windows_wait_event" => Ok(
                match self.windows.wait_event().map_err(RuntimeError::Message)? {
                    Some(event) => RuntimeValue::list(vec![
                        RuntimeValue::new(RuntimeData::Int(event.window), ProtectionLevel::Av),
                        RuntimeValue::new(RuntimeData::Int(event.message), ProtectionLevel::Av),
                        RuntimeValue::new(RuntimeData::Int(event.wparam), ProtectionLevel::Av),
                        RuntimeValue::new(RuntimeData::Int(event.lparam), ProtectionLevel::Av),
                        RuntimeValue::new(RuntimeData::Int(event.source), ProtectionLevel::Av),
                        RuntimeValue::new(RuntimeData::Int(event.code), ProtectionLevel::Av),
                        RuntimeValue::new(RuntimeData::Int(event.control_id), ProtectionLevel::Av),
                    ]),
                    None => RuntimeValue::none(ProtectionLevel::Av),
                },
            ),
            "windows_create_control" => {
                let parent = runtime_int(&args[0], "windows::create_control parent")?;
                let class_name = runtime_str(&args[1], "windows::create_control class_name")?;
                let text = runtime_str(&args[2], "windows::create_control text")?;
                let control = self
                    .windows
                    .create_control(
                        parent,
                        &class_name,
                        &text,
                        runtime_int(&args[3], "windows::create_control id")?,
                        runtime_int(&args[4], "windows::create_control x")?,
                        runtime_int(&args[5], "windows::create_control y")?,
                        runtime_int(&args[6], "windows::create_control width")?,
                        runtime_int(&args[7], "windows::create_control height")?,
                        runtime_int(&args[8], "windows::create_control style")?,
                        runtime_int(&args[9], "windows::create_control extended_style")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(control),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_window_text" => {
                let window = runtime_int(&args[0], "windows::set_window_text window")?;
                let text = runtime_str(&args[1], "windows::set_window_text text")?;
                let changed = self
                    .windows
                    .set_window_text(window, &text)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_window_text" => {
                let window = runtime_int(&args[0], "windows::window_text window")?;
                let text = self
                    .windows
                    .window_text(window)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::str(text))
            }
            "windows_move_window" => {
                let moved = self
                    .windows
                    .move_window(
                        runtime_int(&args[0], "windows::move_window window")?,
                        runtime_int(&args[1], "windows::move_window x")?,
                        runtime_int(&args[2], "windows::move_window y")?,
                        runtime_int(&args[3], "windows::move_window width")?,
                        runtime_int(&args[4], "windows::move_window height")?,
                        runtime_bool_value(&args[5], "windows::move_window repaint")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(moved),
                    ProtectionLevel::Av,
                ))
            }
            "windows_selection" => {
                let control = runtime_int(&args[0], "windows::selection control")?;
                let (start, end) = self
                    .windows
                    .selection(control)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::list(vec![
                    RuntimeValue::new(RuntimeData::Int(start), ProtectionLevel::Av),
                    RuntimeValue::new(RuntimeData::Int(end), ProtectionLevel::Av),
                ]))
            }
            "windows_set_selection" => {
                let changed = self
                    .windows
                    .set_selection(
                        runtime_int(&args[0], "windows::set_selection control")?,
                        runtime_int(&args[1], "windows::set_selection start")?,
                        runtime_int(&args[2], "windows::set_selection end")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_replace_selection" => {
                let changed = self
                    .windows
                    .replace_selection(
                        runtime_int(&args[0], "windows::replace_selection control")?,
                        &runtime_str(&args[1], "windows::replace_selection text")?,
                        runtime_bool_value(&args[2], "windows::replace_selection can_undo")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_line_count" => {
                let count = self
                    .windows
                    .line_count(runtime_int(&args[0], "windows::line_count control")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(count),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_text_color" => {
                let changed = self
                    .windows
                    .set_text_color(
                        runtime_int(&args[0], "windows::set_text_color control")?,
                        runtime_int(&args[1], "windows::set_text_color start")?,
                        runtime_int(&args[2], "windows::set_text_color end")?,
                        runtime_int(&args[3], "windows::set_text_color color")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_background_color" => {
                let changed = self
                    .windows
                    .set_background_color(
                        runtime_int(&args[0], "windows::set_background_color control")?,
                        runtime_int(&args[1], "windows::set_background_color start")?,
                        runtime_int(&args[2], "windows::set_background_color end")?,
                        runtime_int(&args[3], "windows::set_background_color color")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_text_bold" => {
                let changed = self
                    .windows
                    .set_text_bold(
                        runtime_int(&args[0], "windows::set_text_bold control")?,
                        runtime_int(&args[1], "windows::set_text_bold start")?,
                        runtime_int(&args[2], "windows::set_text_bold end")?,
                        runtime_bool_value(&args[3], "windows::set_text_bold enabled")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_text_font" => {
                let changed = self
                    .windows
                    .set_text_font(
                        runtime_int(&args[0], "windows::set_text_font control")?,
                        runtime_int(&args[1], "windows::set_text_font start")?,
                        runtime_int(&args[2], "windows::set_text_font end")?,
                        &runtime_str(&args[3], "windows::set_text_font face")?,
                        runtime_int(&args[4], "windows::set_text_font points")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(changed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_run_process" => {
                let output = apl_windows::run_process(
                    &runtime_str(&args[0], "windows::run_process program")?,
                    &runtime_string_list(&args[1], "windows::run_process arguments")?,
                    &runtime_str(&args[2], "windows::run_process input")?,
                    &runtime_str(&args[3], "windows::run_process working_directory")?,
                )
                .map_err(RuntimeError::Message)?;
                Ok(runtime_process_output(output))
            }
            "windows_start_process" => {
                let process = self
                    .windows
                    .start_process(
                        &runtime_str(&args[0], "windows::start_process program")?,
                        &runtime_string_list(&args[1], "windows::start_process arguments")?,
                        &runtime_str(&args[2], "windows::start_process input")?,
                        &runtime_str(&args[3], "windows::start_process working_directory")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(process),
                    ProtectionLevel::Av,
                ))
            }
            "windows_start_interactive_process" => {
                let process = self
                    .windows
                    .start_interactive_process(
                        &runtime_str(&args[0], "windows::start_interactive_process program")?,
                        &runtime_string_list(
                            &args[1],
                            "windows::start_interactive_process arguments",
                        )?,
                        &runtime_str(
                            &args[2],
                            "windows::start_interactive_process working_directory",
                        )?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(process),
                    ProtectionLevel::Av,
                ))
            }
            "windows_write_process_stdin" => {
                let written = self
                    .windows
                    .write_process_stdin(
                        runtime_int(&args[0], "windows::write_process_stdin process")?,
                        &runtime_str(&args[1], "windows::write_process_stdin text")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(written),
                    ProtectionLevel::Av,
                ))
            }
            "windows_close_process_stdin" => {
                let closed = self
                    .windows
                    .close_process_stdin(runtime_int(
                        &args[0],
                        "windows::close_process_stdin process",
                    )?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(closed),
                    ProtectionLevel::Av,
                ))
            }
            "windows_poll_process" => {
                let snapshot = self
                    .windows
                    .poll_process(runtime_int(&args[0], "windows::poll_process process")?)
                    .map_err(RuntimeError::Message)?;
                Ok(runtime_process_snapshot(snapshot))
            }
            "windows_wait_process" | "windows_terminate_process" => {
                let process = runtime_int(&args[0], "Windows process identity")?;
                let output = if name == "windows_wait_process" {
                    self.windows.wait_process(process)
                } else {
                    self.windows.terminate_process(process)
                }
                .map_err(RuntimeError::Message)?;
                Ok(runtime_process_output(output))
            }
            "windows_open_file_dialog" | "windows_save_file_dialog" => {
                let owner = runtime_int(&args[0], "Windows file dialog owner")?;
                let title = runtime_str(&args[1], "Windows file dialog title")?;
                let initial_directory =
                    runtime_str(&args[2], "Windows file dialog initial directory")?;
                let file_name = runtime_str(&args[3], "Windows file dialog file name")?;
                let filter_name = runtime_str(&args[4], "Windows file dialog filter name")?;
                let filter_pattern = runtime_str(&args[5], "Windows file dialog filter pattern")?;
                let default_extension =
                    runtime_str(&args[6], "Windows file dialog default extension")?;
                let selected = if name == "windows_open_file_dialog" {
                    self.windows.open_file_dialog(
                        owner,
                        &title,
                        &initial_directory,
                        &file_name,
                        &filter_name,
                        &filter_pattern,
                        &default_extension,
                    )
                } else {
                    self.windows.save_file_dialog(
                        owner,
                        &title,
                        &initial_directory,
                        &file_name,
                        &filter_name,
                        &filter_pattern,
                        &default_extension,
                    )
                }
                .map_err(RuntimeError::Message)?;
                Ok(match selected {
                    Some(path) => RuntimeValue::str(path),
                    None => RuntimeValue::none(ProtectionLevel::Av),
                })
            }
            "windows_can_undo" => {
                let result = self
                    .windows
                    .can_undo(runtime_int(&args[0], "windows::can_undo control")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_undo" => {
                let result = self
                    .windows
                    .undo(runtime_int(&args[0], "windows::undo control")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_can_redo" => {
                let result = self
                    .windows
                    .can_redo(runtime_int(&args[0], "windows::can_redo control")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_redo" => {
                let result = self
                    .windows
                    .redo(runtime_int(&args[0], "windows::redo control")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_clear_history" => {
                let result = self
                    .windows
                    .clear_history(runtime_int(&args[0], "windows::clear_history control")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_event_mask" => {
                let mask = self
                    .windows
                    .event_mask(runtime_int(&args[0], "windows::event_mask control")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(mask),
                    ProtectionLevel::Av,
                ))
            }
            "windows_set_event_mask" => {
                let previous = self
                    .windows
                    .set_event_mask(
                        runtime_int(&args[0], "windows::set_event_mask control")?,
                        runtime_int(&args[1], "windows::set_event_mask mask")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(previous),
                    ProtectionLevel::Av,
                ))
            }
            "windows_first_visible_line" => {
                let line = self
                    .windows
                    .first_visible_line(runtime_int(
                        &args[0],
                        "windows::first_visible_line control",
                    )?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(line),
                    ProtectionLevel::Av,
                ))
            }
            "windows_scroll_lines" => {
                let result = self
                    .windows
                    .scroll_lines(
                        runtime_int(&args[0], "windows::scroll_lines control")?,
                        runtime_int(&args[1], "windows::scroll_lines lines")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_focus" => {
                let result = self
                    .windows
                    .focus(runtime_int(&args[0], "windows::focus window")?)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(result),
                    ProtectionLevel::Av,
                ))
            }
            "windows_find_text" => {
                let found = self
                    .windows
                    .find_text(
                        runtime_int(&args[0], "windows::find_text control")?,
                        &runtime_str(&args[1], "windows::find_text text")?,
                        runtime_int(&args[2], "windows::find_text start")?,
                        runtime_int(&args[3], "windows::find_text end")?,
                        runtime_bool_value(&args[4], "windows::find_text match_case")?,
                        runtime_bool_value(&args[5], "windows::find_text whole_word")?,
                    )
                    .map_err(RuntimeError::Message)?;
                Ok(match found {
                    Some((start, end)) => RuntimeValue::list(vec![
                        RuntimeValue::new(RuntimeData::Int(start), ProtectionLevel::Av),
                        RuntimeValue::new(RuntimeData::Int(end), ProtectionLevel::Av),
                    ]),
                    None => RuntimeValue::none(ProtectionLevel::Av),
                })
            }
            "timer_start" => {
                self.timer
                    .start()
                    .map_err(|error| RuntimeError::Message(error.to_owned()))?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "timer_stop" => {
                self.timer
                    .stop()
                    .map_err(|error| RuntimeError::Message(error.to_owned()))?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "timer_elapsed" => Ok(RuntimeValue::new(
                RuntimeData::Float(
                    self.timer
                        .elapsed()
                        .map_err(|error| RuntimeError::Message(error.to_owned()))?
                        .as_secs_f64(),
                ),
                ProtectionLevel::Av,
            )),
            "now_utc" => Ok(RuntimeValue::list(
                utc_datetime_fields()
                    .map_err(|error| RuntimeError::Message(error.to_owned()))?
                    .into_iter()
                    .map(|field| RuntimeValue::new(RuntimeData::Int(field), ProtectionLevel::Av))
                    .collect(),
            )),
            "net_connect" => {
                net_public(&args[0], "network host")?;
                net_public(&args[1], "network port")?;
                let host = runtime_str(&args[0], "net::connect host")?;
                let port = net_port(&args[1], "net::connect port")?;
                if port == 0 {
                    return Err(RuntimeError::Message("net::connect port must be greater than zero".to_owned()));
                }
                let Ok(addresses) = (host.as_str(), port).to_socket_addrs() else {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                };
                let Some(stream) = addresses
                    .filter_map(|address| {
                        TcpStream::connect_timeout(&address, Duration::from_secs(10)).ok()
                    })
                    .next()
                else {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                };
                let _ = stream.set_nodelay(true);
                let id = self.net.insert(NetSocket::Stream(stream))?;
                Ok(RuntimeValue::new(RuntimeData::Int(id), ProtectionLevel::Av))
            }
            "net_tls_connect" => {
                net_public(&args[0], "network TLS host")?;
                net_public(&args[1], "network TLS port")?;
                let host = runtime_str(&args[0], "net::tls_connect host")?;
                let port = net_port(&args[1], "net::tls_connect port")?;
                if port == 0 {
                    return Err(RuntimeError::Message("net::tls_connect port must be greater than zero".to_owned()));
                }
                let Ok(addresses) = (host.as_str(), port).to_socket_addrs() else {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                };
                let Some(stream) = addresses
                    .filter_map(|address| TcpStream::connect_timeout(&address, Duration::from_secs(10)).ok())
                    .next()
                else {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                };
                let _ = stream.set_nodelay(true);
                #[cfg(target_os = "linux")]
                let tls = linux_tls_stream(&host, stream)?;
                #[cfg(windows)]
                let connector = TlsConnector::new()
                    .map_err(|error| RuntimeError::Message(format!("TLS connector failed: {error}")))?;
                #[cfg(windows)]
                let tls = connector
                    .connect(host.as_str(), stream)
                    .map_err(|error| RuntimeError::Message(format!("TLS handshake failed: {error}")))?;
                let id = self.net.insert(NetSocket::TlsStream(tls))?;
                Ok(RuntimeValue::new(RuntimeData::Int(id), ProtectionLevel::Av))
            }
            "net_listen" => {
                net_public(&args[0], "network host")?;
                net_public(&args[1], "network port")?;
                let host = runtime_str(&args[0], "net::listen host")?;
                let port = net_port(&args[1], "net::listen port")?;
                let Ok(listener) = TcpListener::bind((host.as_str(), port)) else {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                };
                // A nonblocking listener makes `accept` a poll operation and
                // prevents an APL program from hanging the whole host VM.
                let _ = listener.set_nonblocking(true);
                let id = self.net.insert(NetSocket::Listener(listener))?;
                Ok(RuntimeValue::new(RuntimeData::Int(id), ProtectionLevel::Av))
            }
            "net_udp_bind" => {
                net_public(&args[0], "network UDP host")?;
                net_public(&args[1], "network UDP port")?;
                let host = runtime_str(&args[0], "net::udp_bind host")?;
                let port = net_port(&args[1], "net::udp_bind port")?;
                let Ok(socket) = UdpSocket::bind((host.as_str(), port)) else {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                };
                let _ = socket.set_nonblocking(true);
                let id = self.net.insert(NetSocket::Datagram(socket))?;
                Ok(RuntimeValue::new(RuntimeData::Int(id), ProtectionLevel::Av))
            }
            "net_accept" => {
                net_public(&args[0], "network listener ID")?;
                let listener_id = runtime_int(&args[0], "net::accept listener")?;
                let result = match self.net.listener(listener_id)?.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nodelay(true);
                        let id = self.net.insert(NetSocket::Stream(stream))?;
                        RuntimeValue::new(RuntimeData::Int(id), ProtectionLevel::Av)
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock =>
                        RuntimeValue::none(ProtectionLevel::Av),
                    Err(_) => RuntimeValue::none(ProtectionLevel::Av),
                };
                Ok(result)
            }
            "net_send" => {
                net_public(&args[0], "network socket ID")?;
                net_public(&args[1], "network payload")?;
                let socket = runtime_int(&args[0], "net::send socket")?;
                let RuntimeData::Bytes(payload) = &args[1].data else {
                    return Err(RuntimeError::Message("net::send payload must be Bytes".to_owned()));
                };
                let sent = self.net.write_stream(socket, payload)
                    .map_err(|error| RuntimeError::Message(format!("net::send failed: {error:?}")))?;
                Ok(RuntimeValue::new(RuntimeData::Int(sent as i64), ProtectionLevel::Av))
            }
            "net_receive" => {
                net_public(&args[0], "network socket ID")?;
                net_public(&args[1], "network receive limit")?;
                let socket = runtime_int(&args[0], "net::receive socket")?;
                let limit = runtime_int(&args[1], "net::receive limit")?;
                if !(0..=16 * 1024 * 1024).contains(&limit) {
                    return Err(RuntimeError::Message("net::receive limit must be between 0 and 16777216".to_owned()));
                }
                let mut buffer = vec![0u8; limit as usize];
                let received = match self.net.read_stream(socket, &mut buffer) {
                    Ok(0) => return Ok(RuntimeValue::none(ProtectionLevel::Av)),
                    Ok(count) => count,
                    Err(error) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
                        return Ok(RuntimeValue::none(ProtectionLevel::Av)),
                    Err(error) => return Err(RuntimeError::Message(format!("net::receive failed: {error}"))),
                };
                buffer.truncate(received);
                Ok(RuntimeValue::new(RuntimeData::Bytes(buffer), ProtectionLevel::Av))
            }
            "net_udp_send_to" => {
                net_public(&args[0], "network UDP socket ID")?;
                net_public(&args[1], "network UDP host")?;
                net_public(&args[2], "network UDP port")?;
                net_public(&args[3], "network UDP payload")?;
                let socket = runtime_int(&args[0], "net::udp_send_to socket")?;
                let host = runtime_str(&args[1], "net::udp_send_to host")?;
                let port = net_port(&args[2], "net::udp_send_to port")?;
                let RuntimeData::Bytes(payload) = &args[3].data else {
                    return Err(RuntimeError::Message("net::udp_send_to payload must be Bytes".to_owned()));
                };
                let sent = self.net.send_datagram(socket, &host, port, payload)?;
                Ok(RuntimeValue::new(RuntimeData::Int(sent as i64), ProtectionLevel::Av))
            }
            "net_udp_receive_from" => {
                net_public(&args[0], "network UDP socket ID")?;
                net_public(&args[1], "network UDP receive limit")?;
                let socket = runtime_int(&args[0], "net::udp_receive_from socket")?;
                let limit = runtime_int(&args[1], "net::udp_receive_from limit")?;
                if !(0..=16 * 1024 * 1024).contains(&limit) {
                    return Err(RuntimeError::Message("net::udp_receive_from limit must be between 0 and 16777216".to_owned()));
                }
                let mut buffer = vec![0u8; limit as usize];
                let (received, address) = match self.net.receive_datagram(socket, &mut buffer) {
                    Ok(value) => value,
                    Err(error) if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
                        return Ok(RuntimeValue::none(ProtectionLevel::Av)),
                    Err(error) => return Err(RuntimeError::Message(format!("net::udp_receive_from failed: {error}"))),
                };
                buffer.truncate(received);
                Ok(RuntimeValue::list(vec![
                    RuntimeValue::new(RuntimeData::Bytes(buffer), ProtectionLevel::Av),
                    RuntimeValue::str(address.ip().to_string()),
                    RuntimeValue::new(RuntimeData::Int(i64::from(address.port())), ProtectionLevel::Av),
                ]))
            }
            "net_close" => {
                net_public(&args[0], "network socket ID")?;
                let socket = runtime_int(&args[0], "net::close socket")?;
                let Some(handle) = self.net.remove(socket) else {
                    return Ok(RuntimeValue::new(RuntimeData::Bool(false), ProtectionLevel::Av));
                };
                match handle {
                    NetSocket::Stream(stream) => { let _ = stream.shutdown(Shutdown::Both); }
                    #[cfg(windows)]
                    NetSocket::TlsStream(mut stream) => { let _ = stream.shutdown(); }
                    #[cfg(target_os = "linux")]
                    NetSocket::TlsStream(mut stream) => { let _ = stream.get_mut().shutdown(Shutdown::Both); }
                    NetSocket::Listener(_) => {}
                    NetSocket::Datagram(_) => {}
                }
                Ok(RuntimeValue::new(RuntimeData::Bool(true), ProtectionLevel::Av))
            }
            "net_set_timeout" => {
                net_public(&args[0], "network socket ID")?;
                net_public(&args[1], "network timeout")?;
                let socket = runtime_int(&args[0], "net::set_timeout socket")?;
                let milliseconds = runtime_int(&args[1], "net::set_timeout milliseconds")?;
                if milliseconds < 0 {
                    return Err(RuntimeError::Message("net::set_timeout milliseconds must not be negative".to_owned()));
                }
                let timeout = (milliseconds > 0).then(|| Duration::from_millis(milliseconds as u64));
                self.net.set_timeout(socket, timeout)?;
                Ok(RuntimeValue::new(RuntimeData::Bool(true), ProtectionLevel::Av))
            }
            "sha1" | "sha256" | "sha512" | "sha3_384" => {
                let RuntimeData::Bytes(bytes) = &args[0].data else {
                    return Err(RuntimeError::Message(format!(
                        "{name}(value) requires Bytes"
                    )));
                };
                let digest = match name {
                    "sha1" => sha1(bytes),
                    "sha256" => sha256(bytes),
                    "sha512" => sha512(bytes),
                    "sha3_384" => sha3_384(bytes),
                    _ => unreachable!(),
                };
                Ok(RuntimeValue::new(
                    RuntimeData::Bytes(digest),
                    args[0].protection,
                ))
            }
            "data_getline" => {
                if args[1].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret APD path".to_owned()));
                }
                let index = runtime_int(&args[0], "data::getline index")?;
                if index < 0 {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                }
                let path = runtime_str(&args[1], "data::getline path")?;
                let records = apd_records(&path)?;
                let Some(statement) = records.get(
                    usize::try_from(index)
                        .map_err(|_| RuntimeError::Message("data::getline index is too large".to_owned()))?,
                ) else {
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                };
                apd_statement_value(statement)
            }
            "data_count" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret APD path".to_owned()));
                }
                let path = runtime_str(&args[0], "data::count path")?;
                let count = apd_records(&path)?.len();
                Ok(RuntimeValue::new(
                    RuntimeData::Int(i64::try_from(count).map_err(|_| RuntimeError::Message("APD record count is too large".to_owned()))?),
                    ProtectionLevel::Av,
                ))
            }
            "fs_read" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::read path")?;
                let value = if path.starts_with(RESOURCE_URI_PREFIX) {
                    portable_resource_path(&path)?
                        .and_then(|path| fs::read_to_string(path).ok())
                } else {
                    fs::read_to_string(path).ok()
                };
                Ok(match value {
                    Some(value) => RuntimeValue::str(value),
                    None => RuntimeValue::none(ProtectionLevel::Av),
                })
            }
            "fs_read_bytes" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::read_bytes path")?;
                let value = if path.starts_with(RESOURCE_URI_PREFIX) {
                    portable_resource_path(&path)?
                        .and_then(|path| fs::read(path).ok())
                } else {
                    fs::read(path).ok()
                };
                Ok(value
                    .map(|value| RuntimeValue::new(RuntimeData::Bytes(value), ProtectionLevel::Av))
                    .unwrap_or_else(|| RuntimeValue::none(ProtectionLevel::Av)))
            }
            "fs_write" | "fs_append" => {
                if args[0].effective_protection() != ProtectionLevel::Av || args[1].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem write".to_owned()));
                }
                let path = runtime_str(&args[0], "fs write path")?;
                let text = runtime_str(&args[1], "fs write text")?;
                let result = if name == "fs_write" {
                    fs::write(path, text)
                } else {
                    use std::io::Write;
                    fs::OpenOptions::new().create(true).append(true).open(path)
                        .and_then(|mut file| file.write_all(text.as_bytes()))
                };
                Ok(RuntimeValue::new(RuntimeData::Bool(result.is_ok()), ProtectionLevel::Av))
            }
            "fs_write_bytes" => {
                if args[0].effective_protection() != ProtectionLevel::Av || args[1].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem write".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::write_bytes path")?;
                let RuntimeData::Bytes(value) = &args[1].data else {
                    return Err(RuntimeError::Message("fs::write_bytes(path, value) requires Bytes".to_owned()));
                };
                Ok(RuntimeValue::new(RuntimeData::Bool(fs::write(path, value).is_ok()), ProtectionLevel::Av))
            }
            "fs_exists" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::exists path")?;
                let exists = if path.starts_with(RESOURCE_URI_PREFIX) {
                    portable_resource_path(&path)?.is_some_and(|path| fs::metadata(path).is_ok())
                } else {
                    fs::metadata(path).is_ok()
                };
                Ok(RuntimeValue::new(RuntimeData::Bool(exists), ProtectionLevel::Av))
            }
            "fs_canonicalize" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::canonicalize path")?;
                Ok(match fs::canonicalize(path) {
                    Ok(value) => RuntimeValue::str(value.to_string_lossy().into_owned()),
                    Err(_) => RuntimeValue::none(ProtectionLevel::Av),
                })
            }
            "fs_mkdir" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::mkdir path")?;
                Ok(RuntimeValue::new(RuntimeData::Bool(fs::create_dir_all(path).is_ok()), ProtectionLevel::Av))
            }
            "fs_copy" => {
                if args[0].effective_protection() != ProtectionLevel::Av
                    || args[1].effective_protection() != ProtectionLevel::Av
                {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let source = runtime_str(&args[0], "fs::copy source")?;
                let target = runtime_str(&args[1], "fs::copy target")?;
                Ok(RuntimeValue::new(RuntimeData::Bool(fs::copy(source, target).is_ok()), ProtectionLevel::Av))
            }
            "fs_list" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::list path")?;
                if path.starts_with(RESOURCE_URI_PREFIX) {
                    let Some(path) = portable_resource_path(&path)? else {
                        return Ok(RuntimeValue::none(ProtectionLevel::Av));
                    };
                    let mut names = match fs::read_dir(path) {
                        Ok(entries) => entries
                            .filter_map(|entry| entry.ok())
                            .filter_map(|entry| entry.file_name().into_string().ok())
                            .collect::<Vec<_>>(),
                        Err(_) => return Ok(RuntimeValue::none(ProtectionLevel::Av)),
                    };
                    names.sort();
                    return Ok(RuntimeValue::list(
                        names.into_iter().map(RuntimeValue::str).collect(),
                    ));
                }
                let mut names = match fs::read_dir(path) {
                    Ok(entries) => entries
                        .filter_map(|entry| entry.ok())
                        .filter_map(|entry| entry.file_name().into_string().ok())
                        .collect::<Vec<_>>(),
                    Err(_) => return Ok(RuntimeValue::none(ProtectionLevel::Av)),
                };
                names.sort();
                Ok(RuntimeValue::list(names.into_iter().map(RuntimeValue::str).collect()))
            }
            "fs_is_dir" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::is_dir path")?;
                Ok(RuntimeValue::new(RuntimeData::Bool(fs::metadata(path).map(|metadata| metadata.is_dir()).unwrap_or(false)), ProtectionLevel::Av))
            }
            "fs_size" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::size path")?;
                let size = if path.starts_with(RESOURCE_URI_PREFIX) {
                    portable_resource_path(&path)?
                        .and_then(|path| fs::metadata(path).ok())
                        .and_then(|metadata| i64::try_from(metadata.len()).ok())
                } else {
                    fs::metadata(path).ok().and_then(|metadata| i64::try_from(metadata.len()).ok())
                };
                Ok(match size {
                    Some(size) => RuntimeValue::new(RuntimeData::Int(size), ProtectionLevel::Av),
                    None => RuntimeValue::none(ProtectionLevel::Av),
                })
            }
            "fs_rename" => {
                if args[0].effective_protection() != ProtectionLevel::Av
                    || args[1].effective_protection() != ProtectionLevel::Av
                {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let source = runtime_str(&args[0], "fs::rename source")?;
                let target = runtime_str(&args[1], "fs::rename target")?;
                Ok(RuntimeValue::new(RuntimeData::Bool(fs::rename(source, target).is_ok()), ProtectionLevel::Av))
            }
            "fs_remove_all" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::remove_all path")?;
                let result = match fs::metadata(&path) {
                    Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
                    Ok(_) => fs::remove_file(path),
                    Err(error) => Err(error),
                };
                Ok(RuntimeValue::new(RuntimeData::Bool(result.is_ok()), ProtectionLevel::Av))
            }
            "fs_remove" => {
                if args[0].effective_protection() != ProtectionLevel::Av {
                    return Err(RuntimeError::Message("refusing secret filesystem path".to_owned()));
                }
                let path = runtime_str(&args[0], "fs::remove path")?;
                Ok(RuntimeValue::new(RuntimeData::Bool(fs::remove_file(path).is_ok()), ProtectionLevel::Av))
            }
            "process_run" => {
                for (index, argument) in args.iter().enumerate() {
                    if argument.effective_protection() != ProtectionLevel::Av {
                        return Err(RuntimeError::Message(format!(
                            "refusing secret process argument {}",
                            index + 1
                        )));
                    }
                }
                let program = runtime_str(&args[0], "process::run program")?;
                let arguments = runtime_string_list(&args[1], "process::run arguments")?;
                let input = runtime_str(&args[2], "process::run input")?;
                let working_directory = runtime_str(&args[3], "process::run working_directory")?;
                let mut command = Command::new(program);
                command.args(arguments);
                if !working_directory.is_empty() {
                    command.current_dir(working_directory);
                }
                if input.is_empty() {
                    command.stdin(Stdio::null());
                } else {
                    command.stdin(Stdio::piped());
                }
                command.stdout(Stdio::piped()).stderr(Stdio::piped());
                let mut child = command.spawn().map_err(|error| {
                    RuntimeError::Message(format!("process::run failed to start process: {error}"))
                })?;
                if !input.is_empty() {
                    if let Some(mut stdin) = child.stdin.take() {
                        stdin.write_all(input.as_bytes()).map_err(|error| {
                            RuntimeError::Message(format!("process::run failed to write stdin: {error}"))
                        })?;
                    }
                }
                let output = child.wait_with_output().map_err(|error| {
                    RuntimeError::Message(format!("process::run failed to wait for process: {error}"))
                })?;
                Ok(RuntimeValue::list(vec![
                    RuntimeValue::new(RuntimeData::Int(output.status.code().unwrap_or(-1) as i64), ProtectionLevel::Av),
                    RuntimeValue::str(String::from_utf8_lossy(&output.stdout).into_owned()),
                    RuntimeValue::str(String::from_utf8_lossy(&output.stderr).into_owned()),
                ]))
            }
            "raw_malloc" => {
                let size = runtime_int(&args[0], "memory::malloc size")?;
                let descriptor = self
                    .raw_memory
                    .malloc(size)
                    .map_err(RuntimeError::Message)?;
                Ok(runtime_descriptor(descriptor))
            }
            "raw_realloc" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                let size = runtime_int(&args[1], "memory::realloc size")?;
                let descriptor = self
                    .raw_memory
                    .realloc(id, size)
                    .map_err(RuntimeError::Message)?;
                Ok(runtime_descriptor(descriptor))
            }
            "raw_load" => {
                let address = runtime_int(&args[0], "memory::load address")?;
                let size = runtime_int(&args[1], "memory::load size")?;
                let permissions = runtime_str(&args[2], "memory::load permissions")?;
                let signature = runtime_signature(&args[3])?;
                let descriptor = self
                    .raw_memory
                    .load(address, size, &permissions, signature)
                    .map_err(RuntimeError::Message)?;
                Ok(runtime_descriptor(descriptor))
            }
            "raw_mark" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                self.raw_memory.mark(id).map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "raw_free" => Ok(RuntimeValue::new(
                RuntimeData::Int(self.raw_memory.free_pending() as i64),
                ProtectionLevel::Av,
            )),
            "raw_where" => {
                let selector = runtime_int(&args[1], "memory::where selector")?;
                match selector {
                    0 => {
                        let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                        Ok(RuntimeValue::new(
                            RuntimeData::Int(
                                self.raw_memory
                                    .descriptor(id)
                                    .map_err(RuntimeError::Message)?
                                    .address,
                            ),
                            ProtectionLevel::Av,
                        ))
                    }
                    1 => Ok(RuntimeValue::new(
                        RuntimeData::Int(runtime_pointer_id(&self.raw_memory, &args[0])?),
                        ProtectionLevel::Av,
                    )),
                    2 => Ok(match &arg_forms[0] {
                        ExpressionForm::Variable(name) => RuntimeValue::str(name.clone()),
                        _ => RuntimeValue::none(ProtectionLevel::Av),
                    }),
                    3 => Ok(args[0].clone()),
                    _ => Err(RuntimeError::Message(
                        "memory::where selector must be 0, 1, 2, or 3".to_owned(),
                    )),
                }
            }
            "raw_read" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                let offset = runtime_int(&args[1], "memory::read offset")?;
                let count = runtime_int(&args[2], "memory::read count")?;
                let bytes = self
                    .raw_memory
                    .read(id, offset, count)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bytes(bytes),
                    ProtectionLevel::Av,
                ))
            }
            "raw_write" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                let offset = runtime_int(&args[1], "memory::write offset")?;
                let RuntimeData::Bytes(bytes) = &args[2].data else {
                    return Err(RuntimeError::Message(
                        "memory::write value must be Bytes".to_owned(),
                    ));
                };
                self.raw_memory
                    .write(id, offset, bytes)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "raw_write_le" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                let offset = runtime_int(&args[1], "memory::write_le offset")?;
                let value = runtime_int(&args[2], "memory::write_le value")?;
                let width = match runtime_int(&args[3], "memory::write_le width")? {
                    1 | 2 | 4 | 8 => runtime_int(&args[3], "memory::write_le width")? as usize,
                    _ => {
                        return Err(RuntimeError::Message(
                            "memory::write_le width must be 1, 2, 4, or 8".to_owned(),
                        ))
                    }
                };
                let encoded = value.to_le_bytes();
                self.raw_memory
                    .write(id, offset, &encoded[..width])
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "raw_call" => {
                let id = runtime_pointer_id(&self.raw_memory, &args[0])?;
                let call_args = runtime_call_arguments(&self.raw_memory, &args[1])?;
                let value = self
                    .raw_memory
                    .call(id, &call_args)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(value),
                    ProtectionLevel::Av,
                ))
            }
            "raw_scope_enter" => {
                let policy = runtime_scope_policy(&args[0])?;
                self.raw_memory.enter_scope(policy);
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(true),
                    ProtectionLevel::Av,
                ))
            }
            "raw_scope_exit" => {
                let roots = self.raw_memory_roots();
                let released = self
                    .raw_memory
                    .exit_scope(&roots)
                    .map_err(RuntimeError::Message)?;
                Ok(RuntimeValue::new(
                    RuntimeData::Int(released as i64),
                    ProtectionLevel::Av,
                ))
            }
            "raw_scope_leave" => {
                let value = args[0].clone();
                let mut roots = self.raw_memory_roots();
                collect_runtime_pointer_roots(&value, &mut roots);
                self.raw_memory
                    .exit_scope(&roots)
                    .map_err(RuntimeError::Message)?;
                Ok(value)
            }
            "dict_new" => {
                let RuntimeData::List(entries) = &args[0].data else {
                    return Err(RuntimeError::Message("dict_new requires entry descriptors".into()));
                };
                let mut dictionary = RuntimeDictionary::default();
                let mut key_protection = ProtectionLevel::Av;
                for descriptor in entries.iter() {
                    let RuntimeData::List(parts) = &descriptor.data else {
                        return Err(RuntimeError::Message("invalid dict entry descriptor".into()));
                    };
                    if parts.len() != 4 { return Err(RuntimeError::Message("invalid dict entry descriptor".into())); }
                    let key = dictionary_key(&parts[0])?;
                    key_protection = key_protection.max(parts[0].effective_protection());
                    let value_type = match parts[1].render().as_str() {
                        "Int" => ValueType::Int, "Float" => ValueType::Float, "Bool" => ValueType::Bool,
                        "Str" => ValueType::Str, "Bytes" => ValueType::Bytes, "Json" => ValueType::Json,
                        "List" => ValueType::List, "Dict" => ValueType::Dict,
                        _ => return Err(RuntimeError::Message("invalid dict entry type".into())),
                    };
                    let protection = match parts[2].render().as_str() {
                        "AV" => ProtectionLevel::Av, "ASV" => ProtectionLevel::Asv, "SASV" => ProtectionLevel::Sasv,
                        _ => return Err(RuntimeError::Message("invalid dict entry protection".into())),
                    };
                    let RuntimeData::List(values) = &parts[3].data else {
                        return Err(RuntimeError::Message("dict entry requires values".into()));
                    };
                    if values.is_empty() { return Err(RuntimeError::Message("dict entry requires a base value".into())); }
                    let mut stored = Vec::new();
                    for value in values.iter() {
                        if value.effective_protection() > protection {
                            return Err(RuntimeError::Message("refusing to downgrade dict entry protection".into()));
                        }
                        if !matches!(value.data, RuntimeData::None) && !value.matches_type(value_type) {
                            return Err(RuntimeError::Message("dict entry has the wrong type".into()));
                        }
                        stored.push(value.clone().with_protection(protection));
                    }
                    if dictionary.entries.insert(key, RuntimeDictionaryEntry { value_type, protection, values: stored, depth: 0 }).is_some() {
                        return Err(RuntimeError::Message("duplicate dict key".into()));
                    }
                }
                Ok(RuntimeValue::new(RuntimeData::Dict(Arc::new(dictionary)), key_protection))
            }
            "dict_index_named" => {
                let key = if matches!(args[0].data, RuntimeData::Dict(_)) { args[1].clone() }
                    else { self.lookup(&args[1].render())? };
                self.eval_index(args[0].clone(), key)
            }
            "keypl" | "reserve" | "lock" | "unlock" | "lockIt" | "unlockIt" => {
                let Some(ExpressionForm::Variable(target)) = arg_forms.first() else {
                    return Err(RuntimeError::Message(format!("{name} requires a named Dict")));
                };
                if name == "keypl" {
                    self.set_dict_element(target, args[1].clone(), args[2].clone())?;
                    return Ok(RuntimeValue::none(ProtectionLevel::Av));
                }
                let dictionary_value = self.vtime_mut(target).ok_or_else(|| RuntimeError::Message(format!("unknown dict `{target}`")))?;
                let RuntimeData::Dict(dictionary) = &mut dictionary_value.data else {
                    return Err(RuntimeError::Message(format!("`{target}` is not a Dict")));
                };
                let dictionary = Arc::make_mut(dictionary);
                if name == "lock" {
                    dictionary.depth = dictionary.depth.checked_add(1).ok_or_else(|| RuntimeError::Message("dict lock depth overflow".to_owned()))?;
                } else if name == "unlock" {
                    dictionary.depth = dictionary.depth.checked_sub(1).ok_or_else(|| RuntimeError::Message("dict is not locked".to_owned()))?;
                } else if name == "lockIt" || name == "unlockIt" {
                    let key_value = args[1].clone();
                    let key_protection = key_value.effective_protection();
                    let key = dictionary_key(&key_value)?;
                    let entry = dictionary.entries.get_mut(&key).ok_or_else(|| RuntimeError::Message(format!("unknown dict key {key:?}")))?;
                    if name == "lockIt" {
                        entry.depth = entry.depth.checked_add(1).ok_or_else(|| RuntimeError::Message("dict key lock depth overflow".to_owned()))?;
                    } else {
                        entry.depth = entry.depth.checked_sub(1).ok_or_else(|| RuntimeError::Message(format!("dict key {key:?} is not locked")))?;
                    }
                    dictionary_value.protection = dictionary_value.protection.max(key_protection);
                } else {
                    let key = dictionary_key(&args[1])?;
                    let entry = dictionary.entries.get_mut(&key).ok_or_else(|| RuntimeError::Message(format!("unknown dict key {key:?}")))?;
                    let value = &args[2];
                    if !matches!(value.data, RuntimeData::None) && !value.matches_type(entry.value_type) {
                        return Err(RuntimeError::Message("dict reserve has the wrong type".to_owned()));
                    }
                    if value.effective_protection() > entry.protection {
                        return Err(RuntimeError::Message("refusing to downgrade dict reserve protection".to_owned()));
                    }
                    entry.values.push(value.clone().with_protection(entry.protection));
                    dictionary_value.protection = dictionary_value.protection.max(args[1].effective_protection());
                }
                Ok(RuntimeValue::none(ProtectionLevel::Av))
            }
            "get" => {
                let target = args[0].clone();
                let index = args[1].clone();
                if args.len() == 3 {
                    let protection = target.protection.max(index.protection).max(args[2].effective_protection());
                    let present = match &target.data {
                        RuntimeData::List(values) => resolve_value_index(values.len(), &index).is_some(),
                        RuntimeData::Dict(dictionary) => dictionary_key(&index).ok().and_then(|key| dictionary.entries.get(&key)).and_then(|entry| dictionary.depth.checked_add(entry.depth).and_then(|depth| entry.values.get(depth))).is_some(),
                        _ => false,
                    };
                    return if present {
                        Ok(self.eval_index(target, index)?)
                    } else { Ok(args[2].clone().with_protection(protection)) };
                }
                self.eval_index(target, index)
            }
            "del" => {
                let ExpressionForm::Variable(name) = &arg_forms[0] else {
                    return Err(RuntimeError::Message("del expects list name".to_owned()));
                };
                let list = if let Some(list) = self.vtime_mut(name) { list } else {
                    self.lists.get_mut(name).ok_or_else(|| RuntimeError::Message(format!("unknown list `{name}`")))?
                };
                let protection = list.effective_protection().max(args[1].protection);
                let RuntimeData::List(values) = &mut list.data else {
                    return Err(RuntimeError::Message("del requires List".to_owned()));
                };
                let index = resolve_value_index(values.len(), &args[1]).ok_or_else(|| RuntimeError::Message("del index out of bounds or invalid".to_owned()))?;
                let value = Arc::make_mut(values).remove(index).with_protection(protection);
                list.refresh_list_protection();
                list.protection = list.protection.max(protection);
                Ok(value)
            }
            "pop" => {
                let ExpressionForm::Variable(name) = &arg_forms[0] else {
                    return Err(RuntimeError::Message("pop expects list name".to_owned()));
                };
                self.pop_list(name)
            }
            "split" => {
                let target = args[0].clone();
                let delim = args[1].clone();
                let protection = target
                    .effective_protection()
                    .max(delim.effective_protection());
                let RuntimeData::Str(text) = &target.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                let RuntimeData::Str(separator) = &delim.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                if separator.as_str().is_empty() {
                    return Ok(RuntimeValue::none(protection));
                }
                let parts: Vec<RuntimeValue> = text
                    .as_str()
                    .split(separator.as_str())
                    .map(|s| RuntimeValue::str(s.to_owned()).with_protection(protection))
                    .collect();
                Ok(RuntimeValue::list(parts).with_protection(protection))
            }
            "len" => {
                let target = args[0].clone();
                let protection = target.effective_protection();
                let length = match &target.data {
                    RuntimeData::Str(s) => s.chars.len() as i64,
                    RuntimeData::List(values) => values.len() as i64,
                    RuntimeData::Bytes(b) => b.len() as i64,
                    _ => return Ok(RuntimeValue::none(protection)),
                };
                Ok(RuntimeValue::new(RuntimeData::Int(length), protection))
            }
            "typeof" => {
                let target = &args[0];
                Ok(RuntimeValue::str(target.data.type_name().to_owned())
                    .with_protection(target.effective_protection()))
            }
            "contains" => {
                let target = args[0].clone();
                let sub = args[1].clone();
                let protection = target
                    .effective_protection()
                    .max(sub.effective_protection());
                let RuntimeData::Str(text) = &target.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                let RuntimeData::Str(substr) = &sub.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                Ok(RuntimeValue::new(
                    RuntimeData::Bool(text.as_str().contains(substr.as_str())),
                    protection,
                ))
            }
            "join" => {
                let values = args[0].clone();
                let separator = args[1].clone();
                let protection = values
                    .effective_protection()
                    .max(separator.effective_protection());
                let RuntimeData::List(items) = &values.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                let RuntimeData::Str(separator) = &separator.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                let mut parts = Vec::with_capacity(items.len());
                for item in items.iter() {
                    let RuntimeData::Str(value) = &item.data else {
                        return Ok(RuntimeValue::none(protection));
                    };
                    parts.push(value.as_str());
                }
                Ok(RuntimeValue::str(parts.join(separator.as_str())).with_protection(protection))
            }
            "ord" => {
                let value = args[0].clone();
                let protection = value.effective_protection();
                let RuntimeData::Str(text) = &value.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                let Some(ch) = text.chars.first() else {
                    return Ok(RuntimeValue::none(protection));
                };
                Ok(RuntimeValue::new(
                    RuntimeData::Int(u32::from(*ch) as i64),
                    protection,
                ))
            }
            "char" => {
                let value = args[0].clone();
                let protection = value.effective_protection();
                let RuntimeData::Int(code) = value.data else {
                    return Ok(RuntimeValue::none(protection));
                };
                let Ok(code) = u32::try_from(code) else {
                    return Ok(RuntimeValue::none(protection));
                };
                let Some(ch) = char::from_u32(code) else {
                    return Ok(RuntimeValue::none(protection));
                };
                Ok(RuntimeValue::str(ch.to_string()).with_protection(protection))
            }
            "pow" => {
                let base = args[0].clone();
                let exponent = args[1].clone();
                let protection = base
                    .effective_protection()
                    .max(exponent.effective_protection());
                let data = match (base.data, exponent.data) {
                    (RuntimeData::Int(base), RuntimeData::Int(exponent)) if exponent >= 0 => {
                        let Ok(exponent) = u32::try_from(exponent) else {
                            return Ok(RuntimeValue::none(protection));
                        };
                        let Some(value) = base.checked_pow(exponent) else {
                            return Ok(RuntimeValue::none(protection));
                        };
                        Some(RuntimeData::Int(value))
                    }
                    (RuntimeData::Float(base), RuntimeData::Int(exponent)) if exponent >= 0 => {
                        let Ok(exponent) = i32::try_from(exponent) else {
                            return Ok(RuntimeValue::none(protection));
                        };
                        Some(RuntimeData::Float(base.powi(exponent)))
                    }
                    (RuntimeData::Int(base), RuntimeData::Float(exponent)) => {
                        real_power(base as f64, exponent).map(RuntimeData::Float)
                    }
                    (RuntimeData::Float(base), RuntimeData::Float(exponent)) => {
                        real_power(base, exponent).map(RuntimeData::Float)
                    }
                    _ => None,
                };
                Ok(data.map(|data| RuntimeValue::new(data, protection)).unwrap_or_else(|| RuntimeValue::none(protection)))
            }
            _ => Err(RuntimeError::Message(format!("unknown function `{name}`"))),
        }
    }

    fn eval_index(
        &mut self,
        target: RuntimeValue,
        index: RuntimeValue,
    ) -> Result<RuntimeValue, RuntimeError> {
        let protection = target.effective_protection().max(index.effective_protection());
        match target.data {
            RuntimeData::List(values) => Ok(resolve_value_index(values.len(), &index)
                .and_then(|index| values.get(index))
                .cloned()
                .map(|value| {
                    // A public list is refreshed whenever an element with a
                    // non-public label is inserted.  Therefore an AV list
                    // can take the old cheap path; mixed lists still inspect
                    // the selected element below.
                    if target.protection == ProtectionLevel::Av
                        && index.protection == ProtectionLevel::Av
                    {
                        return value;
                    }
                    let selected_protection = value.effective_protection().max(index.effective_protection());
                    value.with_protection(selected_protection)
                })
                .unwrap_or_else(|| RuntimeValue::none(protection))),
            RuntimeData::Dict(dictionary) => {
                let key = dictionary_key(&index)?;
                let protection = target.protection.max(index.protection);
                Ok(match dictionary.entries.get(&key) {
                    Some(entry) => dictionary.depth.checked_add(entry.depth)
                        .and_then(|depth| entry.values.get(depth)).cloned()
                        .unwrap_or_else(|| RuntimeValue::none(entry.protection))
                        .with_protection(protection.max(entry.protection)),
                    None => RuntimeValue::none(protection),
                })
            }
            RuntimeData::Str(value) => Ok(value
                .chars
                .get(resolve_value_index(value.chars.len(), &index).unwrap_or(usize::MAX))
                .map(|ch| RuntimeValue::str(ch.to_string()).with_protection(protection))
                .unwrap_or_else(|| RuntimeValue::none(protection))),
            RuntimeData::Bytes(value) => Ok(value
                .get(resolve_value_index(value.len(), &index).unwrap_or(usize::MAX))
                .map(|b| RuntimeValue::new(RuntimeData::Int(*b as i64), protection))
                .unwrap_or_else(|| RuntimeValue::none(protection))),
            _ => Ok(RuntimeValue::none(protection)),
        }
    }

    fn eval_slice(
        &self,
        target: RuntimeValue,
        start: RuntimeValue,
        end: RuntimeValue,
        step: RuntimeValue,
    ) -> Result<RuntimeValue, RuntimeError> {
        let protection = target.effective_protection().max(start.protection).max(end.protection).max(step.protection);
        let length = match &target.data {
            RuntimeData::List(values) => values.len(),
            RuntimeData::Str(value) => value.chars.len(),
            RuntimeData::Bytes(value) => value.len(),
            _ => return Ok(RuntimeValue::none(protection)),
        };
        let bound = |value: RuntimeValue| match value.data {
            RuntimeData::None => Some(None),
            RuntimeData::Int(n) if n >= 0 => Some(Some(n)),
            RuntimeData::FromEnd(0) => Some(Some(length as i64)),
            RuntimeData::FromEnd(n) if n > 0 => Some(Some(-n)),
            _ => None,
        };
        let (Some(start), Some(end)) = (bound(start), bound(end)) else {
            return Ok(RuntimeValue::none(protection));
        };
        let step = match step.data {
            RuntimeData::None => 1,
            RuntimeData::Int(n) => n,
            _ => return Ok(RuntimeValue::none(protection)),
        };
        if step == 0 {
            return Err(RuntimeError::Message("zero slice step".to_owned()));
        }
        match target.data {
            RuntimeData::Str(value) => {
                let result: String = slice_indices(value.chars.len(), start, end, step)
                    .into_iter()
                    .map(|index| value.chars[index])
                    .collect();
                Ok(RuntimeValue::str(result).with_protection(protection))
            }
            RuntimeData::List(values) => {
                let result: Vec<RuntimeValue> = slice_indices(values.len(), start, end, step)
                    .into_iter()
                    .map(|index| values[index].clone())
                    .collect();
                Ok(RuntimeValue::list(result).with_protection(protection))
            }
            RuntimeData::Bytes(value) => {
                let result: Vec<u8> = slice_indices(value.len(), start, end, step)
                    .into_iter()
                    .map(|index| value[index])
                    .collect();
                Ok(RuntimeValue::new(RuntimeData::Bytes(result), protection))
            }
            _ => Ok(RuntimeValue::none(protection)),
        }
    }
    fn eval_list_element(
        &mut self,
        element: &CompiledListElement,
    ) -> Result<RuntimeValue, RuntimeError> {
        let value = self.eval_expression(&element.value)?;
        if let Some(protection) = element.protection {
            if value.effective_protection() > protection {
                return Err(RuntimeError::Message(
                    "refusing to downgrade list element protection".to_owned(),
                ));
            }
            Ok(value.with_protection(protection))
        } else {
            Ok(value)
        }
    }
    fn eval_unary(
        &self,
        operator: UnaryOperator,
        value: RuntimeValue,
    ) -> Result<RuntimeValue, RuntimeError> {
        let protection = value.protection;
        match (operator, value.data) {
            (UnaryOperator::FromEnd, RuntimeData::Int(n)) => Ok(RuntimeValue::new(RuntimeData::FromEnd(n), protection)),
            (_, RuntimeData::None) => Ok(RuntimeValue::none(protection)),
            (UnaryOperator::Negate, RuntimeData::Int(val)) => val
                .checked_neg()
                .map(|value| RuntimeValue::new(RuntimeData::Int(value), protection))
                .ok_or_else(|| RuntimeError::Message("integer overflow in negate".to_owned())),
            (UnaryOperator::Negate, RuntimeData::Float(val)) => {
                Ok(RuntimeValue::new(RuntimeData::Float(-val), protection))
            }
            (UnaryOperator::Not, RuntimeData::Bool(val)) => {
                Ok(RuntimeValue::new(RuntimeData::Bool(!val), protection))
            }
            _ => Err(RuntimeError::Message("invalid unary operands".to_owned())),
        }
    }

    fn eval_binary(
        &self,
        left: RuntimeValue,
        operator: BinaryOperator,
        right: RuntimeValue,
    ) -> Result<RuntimeValue, RuntimeError> {
        let protection = left.effective_protection().max(right.effective_protection());
        match operator {
            BinaryOperator::Add => match (left.data, right.data) {
                (RuntimeData::Int(a), RuntimeData::Int(b)) => a
                    .checked_add(b)
                    .map(|value| RuntimeValue::new(RuntimeData::Int(value), protection))
                    .ok_or_else(|| RuntimeError::Message("integer overflow in add".to_owned())),
                (RuntimeData::Float(a), RuntimeData::Float(b)) => {
                    Ok(RuntimeValue::new(RuntimeData::Float(a + b), protection))
                }
                (RuntimeData::Str(a), RuntimeData::Str(b)) => {
                    Ok(RuntimeValue::str(format!("{}{}", a.as_str(), b.as_str()))
                        .with_protection(protection))
                }
                (RuntimeData::Int(a), RuntimeData::Float(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a as f64 + b),
                    protection,
                )),
                (RuntimeData::Float(a), RuntimeData::Int(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a + b as f64),
                    protection,
                )),
                _ => Err(RuntimeError::Message("invalid add operands".to_owned())),
            },
            BinaryOperator::Sub => match (left.data, right.data) {
                (RuntimeData::Int(a), RuntimeData::Int(b)) => a
                    .checked_sub(b)
                    .map(|value| RuntimeValue::new(RuntimeData::Int(value), protection))
                    .ok_or_else(|| RuntimeError::Message("integer overflow in sub".to_owned())),
                (RuntimeData::Float(a), RuntimeData::Float(b)) => {
                    Ok(RuntimeValue::new(RuntimeData::Float(a - b), protection))
                }
                (RuntimeData::Int(a), RuntimeData::Float(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a as f64 - b),
                    protection,
                )),
                (RuntimeData::Float(a), RuntimeData::Int(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a - b as f64),
                    protection,
                )),
                _ => Err(RuntimeError::Message("invalid sub operands".to_owned())),
            },
            BinaryOperator::Mul => match (left.data, right.data) {
                (RuntimeData::Int(a), RuntimeData::Int(b)) => a
                    .checked_mul(b)
                    .map(|value| RuntimeValue::new(RuntimeData::Int(value), protection))
                    .ok_or_else(|| RuntimeError::Message("integer overflow in mul".to_owned())),
                (RuntimeData::Float(a), RuntimeData::Float(b)) => {
                    Ok(RuntimeValue::new(RuntimeData::Float(a * b), protection))
                }
                (RuntimeData::Int(a), RuntimeData::Float(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a as f64 * b),
                    protection,
                )),
                (RuntimeData::Float(a), RuntimeData::Int(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a * b as f64),
                    protection,
                )),
                _ => Err(RuntimeError::Message("invalid mul operands".to_owned())),
            },
            BinaryOperator::Div => match (left.data, right.data) {
                (RuntimeData::Int(a), RuntimeData::Int(b)) => {
                    if b == 0 {
                        return Err(RuntimeError::Message("division by zero".to_owned()));
                    }
                    a.checked_div(b)
                        .map(|value| RuntimeValue::new(RuntimeData::Int(value), protection))
                        .ok_or_else(|| RuntimeError::Message("integer overflow in div".to_owned()))
                }
                (RuntimeData::Float(a), RuntimeData::Float(b)) => {
                    Ok(RuntimeValue::new(RuntimeData::Float(a / b), protection))
                }
                (RuntimeData::Int(a), RuntimeData::Float(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a as f64 / b),
                    protection,
                )),
                (RuntimeData::Float(a), RuntimeData::Int(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a / b as f64),
                    protection,
                )),
                _ => Err(RuntimeError::Message("invalid div operands".to_owned())),
            },
            BinaryOperator::Rem => match (left.data, right.data) {
                (RuntimeData::Int(a), RuntimeData::Int(b)) => {
                    if b == 0 {
                        return Err(RuntimeError::Message("remainder by zero".to_owned()));
                    }
                    a.checked_rem(b)
                        .map(|value| RuntimeValue::new(RuntimeData::Int(value), protection))
                        .ok_or_else(|| RuntimeError::Message("integer overflow in rem".to_owned()))
                }
                (RuntimeData::Float(a), RuntimeData::Float(b)) => {
                    Ok(RuntimeValue::new(RuntimeData::Float(a % b), protection))
                }
                (RuntimeData::Int(a), RuntimeData::Float(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a as f64 % b),
                    protection,
                )),
                (RuntimeData::Float(a), RuntimeData::Int(b)) => Ok(RuntimeValue::new(
                    RuntimeData::Float(a % b as f64),
                    protection,
                )),
                _ => Err(RuntimeError::Message("invalid rem operands".to_owned())),
            },
            BinaryOperator::Pow => {
                let data = match (left.data, right.data) {
                    (RuntimeData::Int(base), RuntimeData::Int(exponent)) if exponent >= 0 => {
                        u32::try_from(exponent)
                            .ok()
                            .and_then(|exponent| base.checked_pow(exponent))
                            .map(RuntimeData::Int)
                    }
                    (RuntimeData::Float(base), RuntimeData::Int(exponent)) if exponent >= 0 => {
                        i32::try_from(exponent)
                            .ok()
                            .map(|exponent| RuntimeData::Float(base.powi(exponent)))
                    }
                    (RuntimeData::Int(base), RuntimeData::Float(exponent)) => {
                        real_power(base as f64, exponent).map(RuntimeData::Float)
                    }
                    (RuntimeData::Float(base), RuntimeData::Float(exponent)) => {
                        real_power(base, exponent).map(RuntimeData::Float)
                    }
                    _ => None,
                };
                Ok(data
                    .map(|data| RuntimeValue::new(data, protection))
                    .unwrap_or_else(|| RuntimeValue::none(protection)))
            }
            BinaryOperator::Equal => Ok(RuntimeValue::new(
                RuntimeData::Bool(left.data == right.data),
                protection,
            )),
            BinaryOperator::NotEqual => Ok(RuntimeValue::new(
                RuntimeData::Bool(left.data != right.data),
                protection,
            )),
            BinaryOperator::Greater
            | BinaryOperator::GreaterEqual
            | BinaryOperator::Less
            | BinaryOperator::LessEqual => {
                self.eval_ordering(left.data, operator, right.data, protection)
            }
            BinaryOperator::And => match (left.data, right.data) {
                (RuntimeData::Bool(a), RuntimeData::Bool(b)) => {
                    Ok(RuntimeValue::new(RuntimeData::Bool(a && b), protection))
                }
                _ => Err(RuntimeError::Message("invalid and operands".to_owned())),
            },
            BinaryOperator::Or => match (left.data, right.data) {
                (RuntimeData::Bool(a), RuntimeData::Bool(b)) => {
                    Ok(RuntimeValue::new(RuntimeData::Bool(a || b), protection))
                }
                _ => Err(RuntimeError::Message("invalid or operands".to_owned())),
            },
        }
    }

    fn eval_ordering(
        &self,
        left: RuntimeData,
        operator: BinaryOperator,
        right: RuntimeData,
        protection: ProtectionLevel,
    ) -> Result<RuntimeValue, RuntimeError> {
        let left_type = left.type_name();
        let right_type = right.type_name();
        let result = match (left, right) {
            (RuntimeData::Int(a), RuntimeData::Int(b)) => compare_values(a, b, operator),
            (RuntimeData::Float(a), RuntimeData::Float(b)) => compare_values(a, b, operator),
            _ => {
                return Err(RuntimeError::Message(format!(
                    "invalid ordering operands for {operator:?}: {left_type} and {right_type}"
                )));
            }
        };
        Ok(RuntimeValue::new(RuntimeData::Bool(result), protection))
    }

    fn eval_bool(&mut self, expression: &CompiledExpression) -> Result<bool, RuntimeError> {
        let value = self.eval_expression(expression)?;
        self.runtime_bool(value)
    }

    fn runtime_bool(&self, value: RuntimeValue) -> Result<bool, RuntimeError> {
        if value.effective_protection() != ProtectionLevel::Av && self.secret_visible_depth == 0 {
            return Err(RuntimeError::Message("secret-dependent control flow denied".to_owned()));
        }
        match value.data {
            RuntimeData::Bool(value) => Ok(value),
            RuntimeData::None => Ok(false),
            _ => Err(RuntimeError::Message("condition is not Bool".to_owned())),
        }
    }

    fn apply_arithmetic(
        &self,
        current: RuntimeValue,
        right: RuntimeValue,
        operator: AssignmentOperator,
    ) -> Result<RuntimeValue, RuntimeError> {
        let binary = match operator {
            AssignmentOperator::Assign => unreachable!(),
            AssignmentOperator::AddAssign => BinaryOperator::Add,
            AssignmentOperator::SubAssign => BinaryOperator::Sub,
            AssignmentOperator::MulAssign => BinaryOperator::Mul,
            AssignmentOperator::DivAssign => BinaryOperator::Div,
            AssignmentOperator::RemAssign => BinaryOperator::Rem,
        };
        self.eval_binary(current, binary, right)
    }
    fn pop_list(&mut self, name: &str) -> Result<RuntimeValue, RuntimeError> {
        if let Some(list) = self.vtime_mut(name) {
            return pop_list_value(list);
        }
        let Some(list) = self.lists.get_mut(name) else {
            return Ok(RuntimeValue::none(ProtectionLevel::Av));
        };
        pop_list_value(list)
    }

    fn add_to_list(&mut self, name: &str, value: RuntimeValue) -> Result<(), RuntimeError> {
        if let Some(list) = self.vtime_mut(name) {
            return push_list_value(name, list, value);
        }
        let Some(list) = self.lists.get_mut(name) else {
            return Err(RuntimeError::Message(format!("unknown list `{name}`")));
        };
        push_list_value(name, list, value)
    }

    fn set_list_element(
        &mut self,
        name: &str,
        index: RuntimeValue,
        value: RuntimeValue,
    ) -> Result<(), RuntimeError> {
        if let Some(list) = self.vtime_mut(name) {
            return replace_list_value(name, list, index, value);
        }
        let Some(list) = self.lists.get_mut(name) else {
            return Err(RuntimeError::Message(format!("unknown list `{name}`")));
        };
        replace_list_value(name, list, index, value)
    }

    fn set_dict_element(&mut self, name: &str, key: RuntimeValue, value: RuntimeValue) -> Result<(), RuntimeError> {
        let key_protection = key.effective_protection();
        let key = dictionary_key(&key)?;
        let dict = self.vtime_mut(name).ok_or_else(|| RuntimeError::Message(format!("unknown dict `{name}`")))?;
        let RuntimeData::Dict(dictionary) = &mut dict.data else {
            return Err(RuntimeError::Message(format!("`{name}` is not a dict")));
        };
        let dictionary = Arc::make_mut(dictionary);
        if let Some(entry) = dictionary.entries.get_mut(&key) {
            if !matches!(value.data, RuntimeData::None) && !value.matches_type(entry.value_type) {
                return Err(RuntimeError::Message(format!("dict value type for {key:?} is {}, got {}", entry.value_type, value.data.type_name())));
            }
            if value.effective_protection() > entry.protection {
                return Err(RuntimeError::Message(format!("refusing to downgrade protection of dict key {key:?}")));
            }
            let Some(depth) = dictionary.depth.checked_add(entry.depth) else {
                return Err(RuntimeError::Message("dict lock depth overflow".to_owned()));
            };
            let Some(slot) = entry.values.get_mut(depth) else {
                return Err(RuntimeError::Message("dict reserve is missing; append it with reserve".to_owned()));
            };
            *slot = value.with_protection(entry.protection);
        } else {
            if dictionary.depth != 0 {
                return Err(RuntimeError::Message("cannot add a dict key while locked".to_owned()));
            }
            let value_type = match &value.data {
                RuntimeData::Int(_) => ValueType::Int,
                RuntimeData::Float(_) => ValueType::Float,
                RuntimeData::Bool(_) => ValueType::Bool,
                RuntimeData::Str(_) => ValueType::Str,
                RuntimeData::Bytes(_) => ValueType::Bytes,
                RuntimeData::Json(_) => ValueType::Json,
                RuntimeData::List(_) => ValueType::List,
                RuntimeData::Dict(_) => ValueType::Dict,
                _ => return Err(RuntimeError::Message("new dict key needs a typed value".to_owned())),
            };
            dictionary.entries.insert(key, RuntimeDictionaryEntry {
                value_type, protection: value.effective_protection(), values: vec![value], depth: 0,
            });
        }
        dict.protection = dict.protection.max(key_protection);
        Ok(())
    }

    fn vtime_mut(&mut self, name: &str) -> Option<&mut RuntimeValue> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(value) = scope.get_mut(name) {
                return Some(value);
            }
        }
        None
    }

    fn pick_items(&self, value: RuntimeValue) -> Result<Vec<RuntimeValue>, RuntimeError> {
        let protection = value.effective_protection();
        if protection != ProtectionLevel::Av {
            return Err(RuntimeError::Message("secret-dependent control flow denied".to_owned()));
        }
        match value.data {
            RuntimeData::List(values) => Ok(values.as_ref().clone()),
            RuntimeData::Str(value) => Ok(value
                .chars
                .iter()
                .copied()
                .map(|ch| RuntimeValue::str(ch.to_string()).with_protection(protection))
                .collect()),
            RuntimeData::Bytes(value) => Ok(value
                .into_iter()
                .map(|byte| RuntimeValue::new(RuntimeData::Int(i64::from(byte)), protection))
                .collect()),
            _ => Err(RuntimeError::Message("value is not pickable".to_owned())),
        }
    }

    fn train_field_value(&self, name: &str) -> Result<RuntimeValue, RuntimeError> {
        if self.vtime_exists(name) {
            return Err(RuntimeError::Message(format!("threads transfer cannot use temporary `{name}`")));
        }
        self.absolute.get(name).map(|slot| slot.current.clone())
            .or_else(|| self.lists.get(name).cloned())
            .ok_or_else(|| RuntimeError::Message(format!("unknown train or station slot `{name}`")))
    }

    fn train_replace_slot(&mut self, name: &str, value: RuntimeValue) -> RuntimeValue {
        if let Some(slot) = self.absolute.get_mut(name) {
            return std::mem::replace(&mut slot.current, value);
        }
        std::mem::replace(self.lists.get_mut(name).expect("validated list slot"), value)
    }

    fn train_clear_slot(&mut self, name: &str) -> Result<(), RuntimeError> {
        let context = self.train_context.as_ref().ok_or_else(||
            RuntimeError::Message("threads::clear requires an admitted train".to_owned()))?;
        if context.read_only.contains(name) {
            return Err(RuntimeError::Message(format!("station field `{name}` is read-only")));
        }
        let current = self.train_field_value(name)?;
        let protection = self.absolute.get(name)
            .map(|slot| variable_kind_protection(slot.kind))
            .unwrap_or_else(|| current.effective_protection());
        self.train_replace_slot(name, RuntimeValue::none(protection));
        Ok(())
    }

    fn train_copy_slot(&mut self, source: &str, destination: &str) -> Result<(), RuntimeError> {
        let context = self.train_context.as_ref().ok_or_else(||
            RuntimeError::Message("threads::copy requires an admitted train".to_owned()))?;
        if !context.station_fields.contains(source) || context.station_fields.contains(destination) {
            return Err(RuntimeError::Message("threads::copy requires a station source and private destination".to_owned()));
        }
        let value = self.train_field_value(source)?;
        if matches!(value.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("source slot `{source}` is empty")));
        }
        if !matches!(value.data, RuntimeData::Int(_) | RuntimeData::Float(_) | RuntimeData::Bool(_)
            | RuntimeData::Str(_) | RuntimeData::Bytes(_)) {
            return Err(RuntimeError::Message("threads::copy supports only scalar values".to_owned()));
        }
        let slot = self.absolute.get(destination).ok_or_else(||
            RuntimeError::Message(format!("unknown private scalar slot `{destination}`")))?;
        if !matches!(slot.current.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` is occupied")));
        }
        if !value.matches_type(slot.value_type) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` has the wrong type")));
        }
        let protection = variable_kind_protection(slot.kind);
        if value.effective_protection() > protection {
            return Err(RuntimeError::Message(format!("refusing to downgrade protection of `{destination}`")));
        }
        self.train_replace_slot(destination, value.with_protection(protection));
        Ok(())
    }

    fn train_snapshot_slot(&mut self, source: &str, destination: &str) -> Result<(), RuntimeError> {
        let context = self.train_context.as_ref().ok_or_else(||
            RuntimeError::Message("threads::snapshot requires an admitted train".to_owned()))?;
        if context.station_fields.contains(source) || !context.station_fields.contains(destination) {
            return Err(RuntimeError::Message("threads::snapshot requires a private source and station destination".to_owned()));
        }
        if context.read_only.contains(destination) {
            return Err(RuntimeError::Message(format!("station field `{destination}` is read-only")));
        }
        let value = self.train_field_value(source)?;
        if matches!(value.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("source slot `{source}` is empty")));
        }
        if !matches!(value.data, RuntimeData::Int(_) | RuntimeData::Float(_) | RuntimeData::Bool(_)
            | RuntimeData::Str(_) | RuntimeData::Bytes(_) | RuntimeData::Json(_)) {
            return Err(RuntimeError::Message("threads::snapshot supports only scalar values".to_owned()));
        }
        let slot = self.absolute.get(destination).ok_or_else(||
            RuntimeError::Message(format!("unknown station scalar slot `{destination}`")))?;
        if !matches!(slot.current.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` is occupied")));
        }
        if !value.matches_type(slot.value_type) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` has the wrong type")));
        }
        let protection = variable_kind_protection(slot.kind);
        if value.effective_protection() > protection {
            return Err(RuntimeError::Message(format!("refusing to downgrade protection of `{destination}`")));
        }
        self.train_replace_slot(destination, value.with_protection(protection));
        Ok(())
    }

    fn train_move_slot(&mut self, source: &str, destination: &str, source_is_station_expected: bool) -> Result<(), RuntimeError> {
        let context = self.train_context.as_ref().ok_or_else(||
            RuntimeError::Message("threads transfer requires an admitted train".to_owned()))?;
        let source_is_station = context.station_fields.contains(source);
        let destination_is_station = context.station_fields.contains(destination);
        if source_is_station != source_is_station_expected || destination_is_station == source_is_station_expected {
            return Err(RuntimeError::Message("threads transfer uses the wrong train/station slots".to_owned()));
        }
        if context.read_only.contains(source) || context.read_only.contains(destination) {
            return Err(RuntimeError::Message("threads transfer requires a writable station field".to_owned()));
        }
        let source_value = self.train_field_value(source)?;
        let destination_value = self.train_field_value(destination)?;
        if matches!(source_value.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("source slot `{source}` is empty")));
        }
        if !matches!(destination_value.data, RuntimeData::None) {
            return Err(RuntimeError::Message(format!("destination slot `{destination}` is occupied")));
        }
        if !train_transferable_value(&source_value) {
            return Err(RuntimeError::Message(format!("source slot `{source}` contains non-transferable identity")));
        }
        let destination_protection = if let Some(slot) = self.absolute.get(destination) {
            if !source_value.matches_type(slot.value_type) {
                return Err(RuntimeError::Message(format!("destination slot `{destination}` has the wrong type")));
            }
            let protection = variable_kind_protection(slot.kind);
            if source_value.effective_protection() > protection {
                return Err(RuntimeError::Message(format!("refusing to downgrade protection of `{destination}`")));
            }
            protection
        } else {
            if !matches!(source_value.data, RuntimeData::List(_)) {
                return Err(RuntimeError::Message(format!("destination slot `{destination}` requires List")));
            }
            destination_value.effective_protection().max(source_value.effective_protection())
        };
        let source_protection = self.absolute.get(source)
            .map(|slot| variable_kind_protection(slot.kind))
            .unwrap_or_else(|| source_value.effective_protection());
        let moved = self.train_replace_slot(source, RuntimeValue::none(source_protection));
        self.train_replace_slot(destination, moved.with_protection(destination_protection));
        Ok(())
    }

    fn assign_existing(&mut self, name: &str, value: RuntimeValue) -> Result<(), RuntimeError> {
        if self.vtime_exists(name) {
            self.update_vtime(name, value);
            return Ok(());
        }
        let Some(slot) = self.absolute.get_mut(name) else {
            return Err(RuntimeError::Message(format!("unknown variable `{name}`")));
        };
        let target_protection = variable_kind_protection(slot.kind);
        if value.effective_protection() > target_protection {
            return Err(RuntimeError::Message(format!(
                "refusing to downgrade protection of `{name}`"
            )));
        }
        let value =
            if value.matches_type(slot.value_type) || matches!(value.data, RuntimeData::None) {
                value.with_protection(target_protection)
            } else {
                RuntimeValue::none(target_protection)
            };
        slot.current = value;
        Ok(())
    }

    fn lookup(&self, name: &str) -> Result<RuntimeValue, RuntimeError> {
        for scope in self.scopes.iter().rev() {
            if let Some(value) = scope.get(name) {
                return Ok(value.clone());
            }
        }
        if let Some(slot) = self.absolute.get(name) {
            return Ok(slot.current.clone());
        }
        if let Some(value) = self.lists.get(name) {
            return Ok(value.clone());
        }
        Err(RuntimeError::Message(format!("unknown variable `{name}`")))
    }

    fn clear_visible_flag(&mut self, name: &str) -> Result<(), RuntimeError> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(slot) = scope.get_mut(name) {
                if slot.effective_protection() != ProtectionLevel::Asv {
                    return Err(RuntimeError::Message(
                        "visible projection source must be ASV".to_owned(),
                    ));
                }
                slot.visible_flag = None;
                slot.visible_int = None;
                return Ok(());
            }
        }
        let Some(slot) = self.absolute.get_mut(name) else {
            return Err(RuntimeError::Message(format!("unknown variable `{name}`")));
        };
        if slot.current.effective_protection() != ProtectionLevel::Asv {
            return Err(RuntimeError::Message(
                "visible projection source must be ASV".to_owned(),
            ));
        }
        slot.current.visible_flag = None;
        slot.current.visible_int = None;
        slot.initial.visible_flag = None;
        slot.initial.visible_int = None;
        Ok(())
    }

    fn set_visible_flag(&mut self, name: &str, value: bool) -> Result<(), RuntimeError> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(slot) = scope.get_mut(name) {
                if slot.effective_protection() != ProtectionLevel::Asv {
                    return Err(RuntimeError::Message(
                        "visible projection source must be ASV".to_owned(),
                    ));
                }
                slot.visible_flag = Some(value);
                slot.visible_int = None;
                return Ok(());
            }
        }
        let Some(slot) = self.absolute.get_mut(name) else {
            return Err(RuntimeError::Message(format!("unknown variable `{name}`")));
        };
        if slot.current.effective_protection() != ProtectionLevel::Asv {
            return Err(RuntimeError::Message(
                "visible projection source must be ASV".to_owned(),
            ));
        }
        slot.current.visible_flag = Some(value);
        slot.current.visible_int = None;
        Ok(())
    }

    fn set_visible_int(&mut self, name: &str, value: i64) -> Result<(), RuntimeError> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(slot) = scope.get_mut(name) {
                if slot.effective_protection() != ProtectionLevel::Asv {
                    return Err(RuntimeError::Message("visible projection source must be ASV".to_owned()));
                }
                slot.visible_flag = None;
                slot.visible_int = Some(value);
                return Ok(());
            }
        }
        let Some(slot) = self.absolute.get_mut(name) else {
            return Err(RuntimeError::Message(format!("unknown variable `{name}`")));
        };
        if slot.current.effective_protection() != ProtectionLevel::Asv {
            return Err(RuntimeError::Message("visible projection source must be ASV".to_owned()));
        }
        slot.current.visible_flag = None;
        slot.current.visible_int = Some(value);
        Ok(())
    }

    fn read_visible_flag(&self, name: &str) -> Result<RuntimeValue, RuntimeError> {
        let value = self.lookup(name)?;
        if value.effective_protection() != ProtectionLevel::Asv {
            return Err(RuntimeError::Message(
                "visible projection source must be ASV".to_owned(),
            ));
        }
        let Some(flag) = value.visible_flag else {
            return Err(RuntimeError::Message(format!(
                "no visible projection has been assigned for `{name}`"
            )));
        };
        Ok(RuntimeValue::new(RuntimeData::Bool(flag), ProtectionLevel::Av))
    }

    fn read_visible_int(&self, name: &str) -> Result<RuntimeValue, RuntimeError> {
        let value = self.lookup(name)?;
        if value.effective_protection() != ProtectionLevel::Asv {
            return Err(RuntimeError::Message("visible projection source must be ASV".to_owned()));
        }
        let Some(number) = value.visible_int else {
            return Err(RuntimeError::Message(format!("no visible integer projection has been assigned for `{name}`")));
        };
        Ok(RuntimeValue::new(RuntimeData::Int(number), ProtectionLevel::Av))
    }

    fn lookup_absolute(&self, name: &str) -> Result<&AbsoluteSlot, RuntimeError> {
        self.absolute
            .get(name)
            .ok_or_else(|| RuntimeError::Message(format!("unknown absolute variable `{name}`")))
    }

    fn with_scope<T>(
        &mut self,
        body: impl FnOnce(&mut Self) -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        self.scopes.push(HashMap::new());
        let result = body(self);
        self.scopes.pop();
        result
    }

    fn declare_vtime(&mut self, name: String, value: RuntimeValue) {
        if self.scopes.is_empty() {
            self.scopes.push(HashMap::new());
        }
        self.scopes.last_mut().unwrap().insert(name, value);
    }

    fn update_vtime(&mut self, name: &str, value: RuntimeValue) {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_owned(), value);
                return;
            }
        }
    }

    fn vtime_exists(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .rev()
            .any(|scope| scope.contains_key(name))
    }

    fn read_input(&mut self, protection: ProtectionLevel) -> Result<RuntimeValue, RuntimeError> {
        let (input, from_argument, slot) = self.input.read()?;
        if from_argument && protection != ProtectionLevel::Av {
            return Err(RuntimeError::Message(format!(
                "secret input cannot be supplied by process argument `-{slot}`"
            )));
        }
        Ok(input
            .map(RuntimeValue::str)
            .unwrap_or_else(|| RuntimeValue::none(protection))
            .with_protection(protection))
    }

    fn read_named_input(&mut self, name: &str) -> RuntimeValue {
        self.input.read_named(name)
            .map(RuntimeValue::str)
            .unwrap_or_else(|| RuntimeValue::none(ProtectionLevel::Av))
    }
}

fn pop_stack_value(stack: &mut Vec<RuntimeValue>) -> Result<RuntimeValue, RuntimeError> {
    stack
        .pop()
        .ok_or_else(|| RuntimeError::Message("compiled expression stack underflow".to_owned()))
}

fn pop_stack_values(
    stack: &mut Vec<RuntimeValue>,
    count: usize,
) -> Result<Vec<RuntimeValue>, RuntimeError> {
    if stack.len() < count {
        return Err(RuntimeError::Message(
            "compiled expression stack underflow".to_owned(),
        ));
    }
    let start = stack.len() - count;
    Ok(stack.split_off(start))
}

fn pop_optional_stack_value(
    stack: &mut Vec<RuntimeValue>,
    has_value: bool,
) -> Result<RuntimeValue, RuntimeError> {
    if !has_value {
        return Ok(RuntimeValue::none(ProtectionLevel::Av));
    }
    pop_stack_value(stack)
}

fn push_list_value(
    name: &str,
    list: &mut RuntimeValue,
    value: RuntimeValue,
) -> Result<(), RuntimeError> {
    let RuntimeData::List(values) = &mut list.data else {
        return Err(RuntimeError::Message(format!("`{name}` is not a list")));
    };
    list.protection = list.protection.max(value.effective_protection());
    Arc::make_mut(values).push(value);
    Ok(())
}

fn replace_list_value(
    name: &str,
    list: &mut RuntimeValue,
    index: RuntimeValue,
    value: RuntimeValue,
) -> Result<(), RuntimeError> {
    let RuntimeData::List(values) = &mut list.data else {
        return Err(RuntimeError::Message(format!("`{name}` is not a list")));
    };
    let position = resolve_value_index(values.len(), &index)
        .ok_or_else(|| RuntimeError::Message("set index out of bounds or invalid".to_owned()))?;
    let protection = index.protection.max(value.effective_protection());
    Arc::make_mut(values)[position] = value.with_protection(protection);
    list.refresh_list_protection();
    Ok(())
}

fn pop_list_value(list: &mut RuntimeValue) -> Result<RuntimeValue, RuntimeError> {
    let protection = list.effective_protection();
    let RuntimeData::List(values) = &mut list.data else {
        return Ok(RuntimeValue::none(protection));
    };
    let popped = Arc::make_mut(values)
        .pop()
        .unwrap_or_else(|| RuntimeValue::none(protection));
    list.refresh_list_protection();
    Ok(popped)
}

impl RuntimeValue {
    fn new(data: RuntimeData, protection: ProtectionLevel) -> Self {
        Self { data, protection, visible_flag: None, visible_int: None }
    }

    fn none(protection: ProtectionLevel) -> Self {
        Self::new(RuntimeData::None, protection)
    }

    fn list(values: Vec<RuntimeValue>) -> Self {
        let protection = values
            .iter()
            .map(RuntimeValue::effective_protection)
            .max()
            .unwrap_or(ProtectionLevel::Av);
        Self::new(RuntimeData::List(Arc::new(values)), protection)
    }

    fn str(value: String) -> Self {
        Self::new(
            RuntimeData::Str(Arc::new(RuntimeString::new(value))),
            ProtectionLevel::Av,
        )
    }

    fn from_ast(value: AstValue) -> Self {
        let data = match value {
            AstValue::Int(value) => RuntimeData::Int(value),
            AstValue::Float(value) => RuntimeData::Float(value),
            AstValue::Bool(value) => RuntimeData::Bool(value),
            AstValue::Str(value) => RuntimeData::Str(Arc::new(RuntimeString::new(value))),
            AstValue::Bytes(value) => RuntimeData::Bytes(value),
            AstValue::Json(value) => RuntimeData::Json(value),
        };
        Self::new(data, ProtectionLevel::Av)
    }

    fn with_protection(mut self, protection: ProtectionLevel) -> Self {
        self.protection = if matches!(&self.data, RuntimeData::List(_)) {
            self.protection.max(protection)
        } else {
            protection
        };
        self
    }

    fn effective_protection(&self) -> ProtectionLevel {
        if let RuntimeData::Dict(dictionary) = &self.data {
            dictionary.entries.values().fold(self.protection, |level, entry| level.max(entry.protection))
        } else {
            self.protection
        }
    }

    fn refresh_list_protection(&mut self) {
        if let RuntimeData::List(values) = &self.data {
            self.protection = values
                .iter()
                .map(RuntimeValue::effective_protection)
                .max()
                .unwrap_or(ProtectionLevel::Av);
        }
    }

    fn matches_type(&self, value_type: ValueType) -> bool {
        matches!(
            (&self.data, value_type),
            (RuntimeData::Int(_), ValueType::Int)
                | (RuntimeData::Float(_), ValueType::Float)
                | (RuntimeData::Bool(_), ValueType::Bool)
                | (RuntimeData::Str(_), ValueType::Str)
                | (RuntimeData::Bytes(_), ValueType::Bytes)
                | (RuntimeData::Json(_), ValueType::Json)
                | (RuntimeData::List(_), ValueType::List)
                | (RuntimeData::Dict(_), ValueType::Dict)
        )
    }

    fn convert(self, value_type: ValueType) -> Self {
        let protection = self.protection;
        if matches!(self.data, RuntimeData::None) {
            return Self::none(protection);
        }
        let converted = match value_type {
            ValueType::Int => match &self.data {
                RuntimeData::Int(value) => Some(RuntimeData::Int(*value)),
                RuntimeData::Float(value)
                    if value.is_finite()
                        && *value >= i64::MIN as f64
                        && *value < -(i64::MIN as f64) =>
                {
                    Some(RuntimeData::Int(*value as i64))
                }
                _ => self.render().parse::<i64>().ok().map(RuntimeData::Int),
            },
            ValueType::Float => self.render().parse::<f64>().ok().map(RuntimeData::Float),
            ValueType::Bool => match self.render().as_str() {
                "true" => Some(RuntimeData::Bool(true)),
                "false" => Some(RuntimeData::Bool(false)),
                _ => None,
            },
            ValueType::Str => Some(RuntimeData::Str(Arc::new(RuntimeString::new(self.render())))),
            // `bytes()` is a conversion, not a serialization operation.  In
            // particular the bootstrap VM receives real Bytes values from
            // intrinsics such as `windows_utf16`; rendering those values first
            // would turn `[65, 0]` into the seven UTF-8 bytes of that text.
            ValueType::Bytes => match &self.data {
                RuntimeData::Bytes(value) => Some(RuntimeData::Bytes(value.clone())),
                RuntimeData::List(values) => {
                    let mut bytes = Vec::with_capacity(values.len());
                    for value in values.iter() {
                        let RuntimeData::Int(value) = &value.data else {
                            return Self::none(protection);
                        };
                        let Ok(value) = u8::try_from(*value) else {
                            return Self::none(protection);
                        };
                        bytes.push(value);
                    }
                    Some(RuntimeData::Bytes(bytes))
                }
                _ => Some(RuntimeData::Bytes(self.render().into_bytes())),
            },
            ValueType::Json => match &self.data {
                RuntimeData::Json(value) => Some(RuntimeData::Json(value.clone())),
                _ => {
                    let rendered = self.render();
                    serde_json::from_str::<serde_json::Value>(&rendered)
                        .ok()
                        .map(|_| RuntimeData::Json(rendered))
                }
            },
            ValueType::List => match self.data {
                RuntimeData::List(values) => Some(RuntimeData::List(values)),
                _ => None,
            },
            ValueType::Dict => match self.data {
                RuntimeData::Dict(values) => Some(RuntimeData::Dict(values)),
                _ => None,
            },
        };
        converted
            .map(|data| Self::new(data, protection))
            .unwrap_or_else(|| Self::none(protection))
    }

    fn render(&self) -> String {
        match &self.data {
            RuntimeData::FromEnd(value) => format!("^{value}"),
            RuntimeData::Int(value) => value.to_string(),
            RuntimeData::Float(value) => value.to_string(),
            RuntimeData::Bool(value) => value.to_string(),
            RuntimeData::Str(value) => value.text.clone(),
            RuntimeData::Bytes(value) => format!("{value:?}"),
            RuntimeData::Json(value) => value.clone(),
            RuntimeData::List(values) => {
                let inner = values
                    .iter()
                    .map(RuntimeValue::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{inner}]")
            }
            // Do not render dictionaries' contents: both keys and values may
            // carry independent secrecy labels. Indexing returns the selected
            // value with its own label for the normal output guard to check.
            RuntimeData::Dict(_) => "<Dict>".to_owned(),
            RuntimeData::None => "NONE".to_owned(),
        }
    }
}

fn debug_variable(name: &str, value: &RuntimeValue) -> DebugVariable {
    let protection = value.effective_protection();
    let rendered = match protection {
        ProtectionLevel::Av => value.render(),
        ProtectionLevel::Asv => "<ASV protected>".to_owned(),
        ProtectionLevel::Sasv => "<SASV protected>".to_owned(),
    };
    DebugVariable {
        name: name.to_owned(),
        value: rendered,
        protection,
    }
}

fn variable_kind_protection(kind: VariableKind) -> ProtectionLevel {
    match kind {
        VariableKind::Av => ProtectionLevel::Av,
        VariableKind::Asv => ProtectionLevel::Asv,
        VariableKind::Sasv => ProtectionLevel::Sasv,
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

fn encode_runtime_value(target: &str, value: RuntimeValue) -> Result<RuntimeValue, RuntimeError> {
    let protection = value.effective_protection();
    match target.to_ascii_lowercase().as_str() {
        "str" | "utf8" => match value.data {
            RuntimeData::Bytes(bytes) => match String::from_utf8(bytes) {
                Ok(text) => Ok(RuntimeValue::new(
                    RuntimeData::Str(Arc::new(RuntimeString::new(text))),
                    protection,
                )),
                Err(_) => Ok(RuntimeValue::none(protection)),
            },
            _ => Ok(value.convert(ValueType::Str)),
        },
        "int" => Ok(value.convert(ValueType::Int)),
        "float" => Ok(value.convert(ValueType::Float)),
        "bool" => Ok(value.convert(ValueType::Bool)),
        "bytes" => Ok(value.convert(ValueType::Bytes)),
        "json" => Ok(value.convert(ValueType::Json)),
        _ => Err(RuntimeError::Message(format!(
            "encode target must be Int, Float, Bool, Str, Bytes, Json, or utf8; got `{target}`"
        ))),
    }
}

fn compare_values<T: PartialOrd>(a: T, b: T, operator: BinaryOperator) -> bool {
    match operator {
        BinaryOperator::Greater => a > b,
        BinaryOperator::GreaterEqual => a >= b,
        BinaryOperator::Less => a < b,
        BinaryOperator::LessEqual => a <= b,
        _ => unreachable!(),
    }
}

/// APL has real floating-point power, not complex arithmetic. `powf` reports
/// a non-real result as NaN, which crosses the language boundary as NONE.
/// Infinity remains an ordinary Float result, matching APL's other Float ops.
fn real_power(base: f64, exponent: f64) -> Option<f64> {
    let result = base.powf(exponent);
    (!result.is_nan()).then_some(result)
}

fn resolve_raw_index(len: usize, index: i64) -> Option<usize> {
    let index = usize::try_from(index).ok()?;
    (index < len).then_some(index)
}

fn resolve_value_index(len: usize, index: &RuntimeValue) -> Option<usize> {
    match index.data {
        RuntimeData::Int(n) => resolve_raw_index(len, n),
        RuntimeData::FromEnd(n) => len.checked_sub(usize::try_from(n).ok()?).filter(|i| *i < len),
        _ => None,
    }
}

fn slice_indices(len: usize, start: Option<i64>, end: Option<i64>, step: i64) -> Vec<usize> {
    debug_assert_ne!(step, 0);

    if step > 0 {
        let mut index = normalize_forward_slice_bound(len, start.unwrap_or(0));
        let end = normalize_forward_slice_bound(len, end.unwrap_or(len as i64));
        let mut indices = Vec::new();

        while index < end {
            indices.push(index as usize);
            let Some(next) = index.checked_add(step as isize) else { break; };
            index = next;
        }

        return indices;
    }

    let mut index = normalize_reverse_slice_start(len, start);
    let end = normalize_reverse_slice_end(len, end);
    let mut indices = Vec::new();

    while index > end {
        if (0..len as isize).contains(&index) {
            indices.push(index as usize);
        }
        let Some(next) = index.checked_add(step as isize) else { break; };
        index = next;
    }

    indices
}

fn normalize_forward_slice_bound(len: usize, bound: i64) -> isize {
    let len = len as isize;
    let index = if bound < 0 {
        len + bound as isize
    } else {
        bound as isize
    };
    index.clamp(0, len)
}

fn normalize_reverse_slice_start(len: usize, start: Option<i64>) -> isize {
    let len = len as isize;
    let Some(start) = start else {
        return len - 1;
    };
    let index = if start < 0 {
        len + start as isize
    } else {
        start as isize
    };
    index.clamp(-1, len - 1)
}

fn normalize_reverse_slice_end(len: usize, end: Option<i64>) -> isize {
    let len = len as isize;
    let Some(end) = end else {
        return -1;
    };
    let index = if end < 0 {
        len + end as isize
    } else {
        end as isize
    };
    index.clamp(-1, len - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use apl_threads::{Engine, PoolRun, Slot, TrainStep};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn train_runtime_hosts_are_movable_between_workers() {
        fn require_send<T: Send>() {}
        require_send::<RawMemoryTable>();
        require_send::<WindowsHost>();
        require_send::<Runtime<'static, 'static>>();
    }

    #[test]
    fn shared_compiled_program_runs_on_another_worker() {
        let source = apl_parser::parse_program("AVInt x = 2\nout x").unwrap();
        let program = Arc::new(compile_program(&source).unwrap());
        let output = std::thread::spawn(move || {
            run_compiled_program_shared(program, vec![])
        }).join().unwrap().unwrap();
        assert_eq!(output.stdout, "2");
    }
    use apl_core::{
        validate_program, Assignment, BinaryOperator, Expression, ListDecl, ListElement, Statement,
        Value, VariableDecl, WhileStatement,
    };

    #[test]
    fn train_plan_splits_code_at_go_without_worker_waits() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  links done\n}\nstation done {\n}\nthread courier {\n  AVInt count = 0\n  start depot\n  count += 1\n  go inbox when true\n  count += 2\n  go done\n  count += 3\n}"
        ).unwrap();
        let stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let thread = program.statements.iter().find_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).unwrap();
        let plan = compile_train_plan(thread, &stations).unwrap();
        assert_eq!(plan.segments.len(), 3);
        assert_eq!(plan.segments.iter().map(|segment| segment.station.as_str()).collect::<Vec<_>>(), ["depot", "inbox", "done"]);
        assert!(plan.segments[0].transition.as_ref().unwrap().1.is_some());
        assert!(plan.segments[1].transition.as_ref().unwrap().1.is_none());
        assert!(plan.segments[2].transition.is_none());
        assert!(plan.blocks[plan.fields].end > plan.blocks[plan.fields].start);
        assert!(plan.segments.iter().all(|segment| plan.blocks[segment.body].end > plan.blocks[segment.body].start));

        let nested = apl_parser::parse_program(
            "thread courier {\n  start depot\n  if true {\n    go inbox\n  }\n}"
        ).unwrap();
        let Statement::ThreadDecl(nested_thread) = &nested.statements[0] else { unreachable!() };
        assert!(compile_train_plan(nested_thread, &stations).unwrap().resumable_body.is_some());
    }

    #[test]
    fn nested_go_preserves_branch_scope_across_park() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  if true {\n    VTime answer = 41\n    go inbox\n    out answer + 1\n  }\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "42");
    }

    #[test]
    fn train_body_cannot_redeclare_station_or_private_slots() {
        let bodies = [
            "AVStr x = \"hidden\"",
            "if true {\n    VTime x = 2\n  }",
            "while (false) (1) {\n    List x = []\n  }",
            "pick ([1]): x {\n    out x\n  }",
        ];
        for body in bodies {
            let source = format!(
                "station depot {{\n  write AVInt x = 1\n}}\nthread courier {{\n  start depot\n  {body}\n}}"
            );
            let program = apl_parser::parse_program(&source).unwrap();
            assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message)) if message.contains("conflicts with a train or station field")), "{body}");
            let Statement::StationDecl(station) = &program.statements[0] else { unreachable!() };
            let Statement::ThreadDecl(thread) = &program.statements[1] else { unreachable!() };
            assert!(matches!(compile_train_plan(thread, &[station.clone()]), Err(RuntimeError::Message(message)) if message.contains("conflicts with a train or station field")), "{body}");
        }
        let source = "station depot {\n}\nthread courier {\n  AVInt cargo = 1\n  start depot\n  if true {\n    AVInt cargo = 2\n  }\n}";
        let program = apl_parser::parse_program(source).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message)) if message.contains("conflicts with a train or station field")));
    }

    #[test]
    fn thread_run_report_keeps_successful_output_after_another_train_fails() {
        let program = apl_parser::parse_program(
            "station broken {\n}\nstation healthy {\n}\nthread crash {\n  start broken\n  fail \"broken\"\n}\nthread survivor {\n  start healthy\n  out \"ok\"\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&program, vec![], &[], 2).unwrap();
        assert_eq!(report.output.stdout, "ok");
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].contains("broken"));
        assert!(report.parked.is_empty());
        let bytes = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes_report_with_arguments(&bytes, vec![], &[]).unwrap(),
            IrRunReport::Threaded(report));
    }

    #[test]
    fn thread_run_report_keeps_finished_output_when_another_train_parks() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n}\nthread producer {\n  start depot\n  out \"P\"\n}\nthread consumer {\n  start depot\n  go inbox when ready == true\n  out \"C\"\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&program, vec![], &[], 2).unwrap();
        assert_eq!(report.output.stdout, "P");
        assert!(report.errors.is_empty());
        assert_eq!(report.parked, vec![("consumer".to_owned(), "inbox".to_owned())]);
    }

    #[test]
    fn thread_program_runs_main_once_before_independent_trains() {
        let program = apl_parser::parse_program(
            "func anys VTime twice(anys VTime value) {\n  return value * 2\n}\nAVInt std::main() {\n  out twice(1)\n  return 0\n}\nstation depot {\n}\nthread first {\n  start depot\n  out twice(10)\n}\nthread second {\n  start depot\n  out twice(20)\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 2).unwrap().stdout, "22040");
        let bytes = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes(&bytes, vec![]).unwrap().stdout, "22040");
    }

    #[test]
    fn thread_library_globals_are_private_to_each_train_and_main() {
        let program = apl_parser::parse_program(
            "AVInt lib.counter = 0\nfunc anys VTime lib.bump() {\n  lib.counter += 1\n  return lib.counter\n}\nAVInt std::main() {\n  out lib::bump()\n  return 0\n}\nstation first_station {\n}\nstation second_station {\n}\nthread first {\n  start first_station\n  out lib::bump()\n}\nthread second {\n  start second_station\n  out lib::bump()\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 2).unwrap().stdout, "111");
        let bytes = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes(&bytes, vec![]).unwrap().stdout, "111");
    }


    #[test]
    fn thread_program_checks_main_shape_and_station_isolation() {
        let no_return = apl_parser::parse_program(
            "AVInt std::main() {\n  out 1\n}\nstation depot {\n}\nthread worker {\n  start depot\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&no_return), Err(RuntimeError::Message(message))
            if message.contains("MainMayNotReturn")));
        let mut wrong_contract = apl_parser::parse_program(
            "AVInt std::main() {\n  return 0\n}\nstation depot {\n}\nthread worker {\n  start depot\n}"
        ).unwrap();
        let Statement::FunctionDecl(main) = &mut wrong_contract.statements[0] else { unreachable!() };
        main.return_contract = apl_core::FunctionContract::exact(ValueType::Str, ProtectionLevel::Av);
        assert!(matches!(compile_thread_program(&wrong_contract), Err(RuntimeError::Message(message))
            if message.contains("must return AVInt")));
        let station_access = apl_parser::parse_program(
            "AVInt std::main() {\n  out value\n  return 0\n}\nstation depot {\n  write AVInt value = 1\n}\nthread worker {\n  start depot\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&station_access), Err(RuntimeError::Message(message))
            if message.contains("cannot access station fields directly")));
        for body in ["return true", "ASVInt hidden = 1\n  return hidden"] {
            let source = format!(
                "AVInt std::main() {{\n  {body}\n}}\nstation depot {{\n}}\nthread worker {{\n  start depot\n  out \"ran\"\n}}"
            );
            let program = apl_parser::parse_program(&source).unwrap();
            assert!(matches!(run_thread_program(&program, vec![], 1), Err(RuntimeError::Message(message))
                if message.contains("std::main must return a public Int")), "{body}");
        }
    }

    #[test]
    fn train_cannot_carry_station_list_view_across_go() {
        let program = apl_parser::parse_program(
            "station depot {\n  links finish\n  read List payload = [[42]]\n}\nstation finish {\n}\nthread courier {\n  start depot\n  if true {\n    VTime view = payload\n    go finish\n    out view[0][0]\n  }\n}"
        ).unwrap();
        let result = run_thread_program(&program, vec![], 1);
        assert!(matches!(&result, Err(RuntimeError::Message(message))
            if message.contains("station-owned view")), "{result:?}");
    }

    #[test]
    fn cancelled_train_cannot_redeposit_station_view_but_keeps_safe_cargo() {
        let program = apl_parser::parse_program(
            "station depot {\n  links finish\n  read List payload = [[42]]\n}\nstation finish {\n  write List leaked = []\n  write List safe_dest = []\n}\nthread courier {\n  List cargo = []\n  List safe = [99]\n  start depot\n  std::add(cargo, payload)\n  go finish\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        let report = session.run_workers_report(1).unwrap();
        assert_eq!(report.errors.len(), 1);
        let id = session.cancelled_train_details()[0].0;
        let mut baggage = session.recover_cancelled_baggage(id).unwrap().unwrap();
        session.clear_station_field("finish", "leaked").unwrap();
        session.clear_station_field("finish", "safe_dest").unwrap();
        assert!(matches!(session.deposit_recovered_slot(&mut baggage, "cargo", "finish", "leaked"),
            Err(RuntimeError::Message(message)) if message.contains("station-owned view")));
        session.deposit_recovered_slot(&mut baggage, "safe", "finish", "safe_dest").unwrap();
    }

    #[test]
    fn pick_frame_cannot_carry_nested_station_list_across_go() {
        let program = apl_parser::parse_program(
            "station depot {\n  links finish\n  read List payload = [[42]]\n}\nstation finish {\n  links finish\n}\nthread courier {\n  start depot\n  pick (payload): item {\n    go finish\n    out item[0]\n  }\n}"
        ).unwrap();
        let result = run_thread_program(&program, vec![], 1);
        assert!(matches!(&result, Err(RuntimeError::Message(message))
            if message.contains("station-owned view")), "{result:?}");
    }

    #[test]
    fn nested_go_guard_parks_without_worker_and_resumes_local_scope() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n}\nthread courier {\n  start depot\n  if true {\n    VTime answer = 41\n    go inbox when ready == true\n    out answer + 1\n  }\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Parked);
        assert_eq!(session.parked_trains(), vec![("courier".to_owned(), "inbox".to_owned())]);
        session.set_station_field("inbox", "ready", AstValue::Bool(true)).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_output().unwrap().unwrap().stdout, "42");
    }

    #[test]
    fn nested_go_in_loop_resumes_after_each_station_change() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox, depot\n}\nstation inbox {\n  links depot, inbox\n}\nthread courier {\n  AVInt passes = 0\n  start depot\n  while (passes < 2) (3) {\n    passes += 1\n    if passes == 1 {\n      go inbox\n      out \"I\"\n    } else {\n      go depot\n      out \"D\"\n    }\n  }\n  out passes\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "ID2");
    }

    #[test]
    fn nested_branch_move_can_continue_with_top_level_move() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  links done\n}\nstation done {\n}\nthread courier {\n  start depot\n  if true {\n    go inbox\n  } else {\n    go inbox\n  }\n  go done\n  out \"ok\"\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "ok");
    }

    #[test]
    fn nested_go_cannot_read_departed_station_field() {
        let program = apl_parser::parse_program(
            "station depot {\n  read AVInt source = 1\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  if true {\n    go inbox\n    out source\n  }\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message))
            if message.contains("unavailable outside its owning station")));
    }

    #[test]
    fn nested_go_rejects_invalid_branch_route_before_execution() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  if true {\n    go inbox\n    go depot\n  }\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message))
            if message.contains("cannot go from `inbox` to `depot`")));
    }

    #[test]
    fn nested_go_in_match_resumes_selected_case_scope() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  match 1 {\n    case 1 {\n      VTime value = 41\n      go inbox\n      out value + 1\n    }\n    case default {\n      go inbox\n      out 0\n    }\n  }\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "42");
    }

    #[test]
    fn nested_go_in_pick_keeps_item_and_handles_continue_break() {
        let program = apl_parser::parse_program(
            "station depot {\n  links depot\n}\nthread courier {\n  start depot\n  pick ([1, 2, 3]): item {\n    go depot\n    if item == 1 {\n      continue\n    }\n    out item\n    break\n  }\n  out \"X\"\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "2X");
    }

    #[test]
    fn train_segments_preserve_private_state_and_station_ownership() {
        let program = apl_parser::parse_program(
            "station depot {\n  write AVInt shared = 1\n  links inbox\n}\nstation inbox {\n  write AVInt result = 0\n}\nthread courier {\n  AVInt local = 2\n  start depot\n  local += shared\n  shared += 1\n  go inbox\n  result = local\n  out result\n}"
        ).unwrap();
        let stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let thread = program.statements.iter().find_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).unwrap();
        let plan = compile_train_plan(thread, &stations).unwrap();
        let mut runtime = Runtime::new(vec![]);
        runtime.program = Some(ProgramHandle::Shared(plan.shared_program()));
        assert!(matches!(runtime.exec_active_block(plan.fields).unwrap(), Flow::None));
        let mut depot = TrainStationStorage::initialize(&stations[0]).unwrap();
        let mut inbox = TrainStationStorage::initialize(&stations[1]).unwrap();

        assert!(matches!(execute_train_segment(&mut runtime, &mut depot, plan.segments[0].body).unwrap(), Flow::None));
        assert_eq!(runtime.absolute["local"].current.data, RuntimeData::Int(3));
        assert!(!runtime.absolute.contains_key("shared"));
        assert_eq!(depot.absolute["shared"].current.data, RuntimeData::Int(2));

        assert!(matches!(execute_train_segment(&mut runtime, &mut inbox, plan.segments[1].body).unwrap(), Flow::None));
        assert_eq!(runtime.stdout, "3");
        assert_eq!(inbox.absolute["result"].current.data, RuntimeData::Int(3));
    }

    #[test]
    fn apl_train_parks_without_worker_and_resumes_after_station_event() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n}\nthread courier {\n  AVInt count = 0\n  start depot\n  count += 1\n  go inbox when ready == true\n  count += 2\n  out count\n}"
        ).unwrap();
        let stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let thread = program.statements.iter().find_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).unwrap();
        let plan = compile_train_plan(thread, &stations).unwrap();
        let mut session = TrainSession::new(plan, &stations, vec![]).unwrap();
        assert_eq!(session.run_workers(2).unwrap(), PoolRun::Parked);
        assert_eq!(session.parked_trains(), vec![("courier".to_owned(), "inbox".to_owned())]);
        assert!(matches!(session.set_station_field("inbox", "ready", AstValue::Int(1)),
            Err(RuntimeError::Message(message)) if message.contains("wrong type")));
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Parked);
        session.set_station_field("inbox", "ready", AstValue::Bool(true)).unwrap();
        assert_eq!(session.run_workers(2).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_output().unwrap().unwrap().stdout, "3");
        assert!(matches!(run_thread_program(&program, vec![], 1), Err(RuntimeError::Message(message))
            if message.contains("`courier` waits for `inbox`")));
    }

    #[test]
    fn quoted_thread_start_resolves_against_the_same_station_graph() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread courier {\n  start \"depot\"\n  out \"ok\"\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "ok");

        let unknown = apl_parser::parse_program(
            "station depot {\n}\nthread courier {\n  start \"missing\"\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&unknown), Err(RuntimeError::Message(message))
            if message.contains("starts at unknown station")));
    }

    #[test]
    fn train_guard_reads_only_named_fields_including_index_and_self_check() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  read List ready = [false, true]\n}\nthread courier {\n  AVInt index = 1\n  start depot\n  go inbox when (ready[index] == true) and (index =self=)\n  out \"ok\"\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 2).unwrap().stdout, "ok");
    }

    #[test]
    fn apl_producer_wakes_parked_consumer_on_one_worker() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n  write AVInt value = 0\n}\nthread consumer {\n  start depot\n  go inbox when ready == true\n  out value\n}\nthread producer {\n  start inbox\n  value = 42\n  ready = true\n}"
        ).unwrap();
        let stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let threads: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).collect();
        let consumer = compile_train_plan(threads[0], &stations).unwrap();
        let producer = compile_train_plan(threads[1], &stations).unwrap();
        let mut session = TrainSession::new(consumer, &stations, vec![]).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Parked);
        let producer_id = session.spawn_train(producer, vec![]).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_output().unwrap().unwrap().stdout, "42");
        assert_eq!(session.take_output_for(producer_id).unwrap().unwrap().stdout, "");
    }

    #[test]
    fn repeated_train_instances_keep_private_lists_and_input_separate() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread worker {\n  List cargo = [0]\n  AVInt number = input\n  start depot\n  std::add(cargo, number)\n  out std::len(cargo)\n  out cargo[1]\n}"
        ).unwrap();
        let (stations, plans) = compile_thread_program(&program).unwrap();
        let plan = plans[0].clone();
        let mut session = TrainSession::new(plan.clone(), &stations, vec!["1".to_owned()]).unwrap();
        let second = session.spawn_train(plan.clone(), vec!["2".to_owned()]).unwrap();
        assert_eq!(session.run_workers(2).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_output().unwrap().unwrap().stdout, "21");
        assert_eq!(session.take_output_for(second).unwrap().unwrap().stdout, "22");

        let third = session.spawn_train(plan, vec!["3".to_owned()]).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_output_for(third).unwrap().unwrap().stdout, "23");
    }

    #[test]
    fn apl_train_spawns_another_declared_train() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  start depot\n  threads::spawn(\"child\")\n  out \"P\"\n}\nthread child {\n  AVInt value = input\n  start depot\n  out value\n}"
        ).unwrap();
        let arguments = ["-1".to_owned(), "7".to_owned()];
        assert_eq!(run_thread_program_with_arguments(&program, vec![], &arguments, 2).unwrap().stdout, "P77");
        let bytes = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes_with_arguments(&bytes, vec![], &arguments).unwrap().stdout, "P77");
    }

    #[test]
    fn apl_join_by_spawned_id_releases_station_on_one_worker() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  threads::join(child_id)\n  out \"P\"\n}\nthread child {\n  start depot\n  out \"C\"\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "PCC");
    }

    #[test]
    fn apl_status_reports_finished_join_target() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  AVStr result = \"\"\n  start depot\n  child_id = threads::spawn(\"child\")\n  threads::join(child_id)\n  result = threads::status(child_id)\n  out result\n}\nthread child {\n  start depot\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "finished");
    }

    #[test]
    fn apl_status_reports_cancelled_join_target() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  AVStr result = \"\"\n  start depot\n  child_id = threads::spawn(\"child\")\n  threads::cancel(child_id)\n  threads::join(child_id)\n  result = threads::status(child_id)\n  out result\n}\nthread child {\n  start depot\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "cancelled");
    }

    #[test]
    fn apl_status_cannot_poll_before_join() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  out threads::status(child_id)\n}\nthread child {\n  start depot\n}"
        ).unwrap();
        assert!(matches!(run_thread_program(&program, vec![], 1), Err(RuntimeError::Message(message))
            if message.contains("completed join")));
    }

    #[test]
    fn apl_cancel_by_spawned_id_releases_joiner_and_preserves_other_instance() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  threads::cancel(child_id)\n  threads::join(child_id)\n  out \"P\"\n}\nthread child {\n  start depot\n  out \"C\"\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "PC");
        let image = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes_with_arguments(&image, vec![], &[]).unwrap().stdout, "PC");
    }

    #[test]
    fn apl_cancel_rejects_unowned_and_secret_ids() {
        let unknown = apl_parser::parse_program(
            "station depot {\n}\nthread worker {\n  start depot\n  threads::cancel(999999)\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&unknown, vec![], &[], 1).unwrap();
        assert!(report.errors.iter().any(|message| message.contains("UnknownTrainHandle(999999)")));

        let secret = apl_parser::parse_program(
            "station depot {\n}\nthread worker {\n  ASVInt target = 1\n  start depot\n  threads::cancel(target)\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&secret, vec![], &[], 1).unwrap();
        assert!(report.errors.iter().any(|message| message.contains("threads::cancel ID must be public")));
    }

    #[test]
    fn typeof_reports_current_none_without_downgrading_secret_values() {
        let source = "AVInt value = std::int(NONE)\nAVStr declared = \"\"\nAVStr level = \"\"\ndeclared, level = info(value)\nout declared\nout \"/\"\nout std::typeof(value)";
        assert_eq!(run_source(source).unwrap(), "Int/NONE");
        let secret = "ASVInt hidden = 5\nout std::typeof(hidden)";
        let program = apl_parser::parse_program(secret).unwrap();
        assert!(matches!(validate_program(&program), Err(apl_core::CheckError::SecretExpressionDenied(_))));
    }

    #[test]
    fn self_hosted_vm_reports_current_none_type() {
        let output = run_source_with_prelude(
            "AVStr source = \"AVInt value = std::int(NONE) \\nout std::typeof(value)\"\nVTime report = bootstrap.run_report(source)\nout get(report, 0)\nout get(get(report, 1), 0)"
        ).unwrap();
        assert_eq!(output, "OKNONE");
    }

    #[test]
    fn apl_recovers_cancelled_list_into_current_station_before_continuing() {
        let program = apl_parser::parse_program(
            "station depot {\n  write List received = []\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  threads::clear(received)\n  child_id = threads::spawn(\"child\")\n  threads::cancel(child_id)\n  threads::join(child_id)\n  threads::recover(child_id, \"cargo\", received)\n  out received[0]\n}\nthread child {\n  List cargo = [\"saved\"]\n  start depot\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "saved");
        let image = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes_with_arguments(&image, vec![], &[]).unwrap().stdout, "saved");
    }

    #[test]
    fn apl_recovers_cargo_after_a_spawned_train_fails() {
        let program = apl_parser::parse_program(
            "station depot {\n  write List received = []\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  threads::clear(received)\n  child_id = threads::spawn(\"child\")\n  threads::join(child_id)\n  threads::recover(child_id, \"cargo\", received)\n  out received[0]\n}\nthread child {\n  List cargo = [\"saved\"]\n  start depot\n  fail \"boom\"\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&program, vec![], &[], 1).unwrap();
        assert_eq!(report.output.stdout, "saved");
        assert!(report.errors.iter().any(|error| error.contains("boom")));
        assert!(report.parked.is_empty());
    }

    #[test]
    fn failed_apl_recovery_keeps_cancelled_cargo_for_host_rescue() {
        let program = apl_parser::parse_program(
            "station depot {\n  write List received = [\"old\"]\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  threads::cancel(child_id)\n  threads::join(child_id)\n  threads::recover(child_id, \"cargo\", received)\n}\nthread child {\n  List cargo = [\"saved\"]\n  start depot\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        session.spawn_train(plans.remove(0), vec![]).unwrap();
        let report = session.run_workers_report(1).unwrap();
        assert!(report.errors.iter().any(|error| format!("{error:?}").contains("occupied")));
        assert_eq!(report.status, PoolRun::Completed);
        assert!(session.cancelled_train_details().iter().any(|(_, name)| name == "parent"));
        let child = session.cancelled_train_details().into_iter()
            .find(|(_, name)| name == "child").unwrap().0;
        let mut baggage = session.recover_cancelled_baggage(child).unwrap().unwrap();
        session.clear_station_field("depot", "received").unwrap();
        session.deposit_recovered_slot(&mut baggage, "cargo", "depot", "received").unwrap();
        assert!(session.deposit_recovered_slot(&mut baggage, "cargo", "depot", "received").is_err());
    }

    #[test]
    fn apl_join_requires_a_standalone_train_statement() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  out threads::join(child_id)\n}\nthread child {\n  start depot\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message))
            if message.contains("threads::join must be a standalone statement")));
    }

    #[test]
    fn apl_join_preserves_nested_loop_frame() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  AVInt count = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  while (count < 1) (-1) {\n    threads::join(child_id)\n    count += 1\n  }\n  out count\n}\nthread child {\n  start depot\n  out \"C\"\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "1CC");
    }

    #[test]
    fn apl_join_rejects_unknown_train_id() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  start depot\n  threads::join(999999)\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&program, vec![], &[], 1).unwrap();
        assert!(report.errors.iter().any(|message| message.contains("UnknownTrainHandle(999999)")));
    }

    #[test]
    fn apl_join_wakes_after_child_failure() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  threads::join(child_id)\n  out \"P\"\n}\nthread child {\n  start depot\n  fail \"bad child\"\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&program, vec![], &[], 1).unwrap();
        assert_eq!(report.output.stdout, "P");
        assert_eq!(report.errors.len(), 2);
        assert!(report.parked.is_empty());
    }

    #[test]
    fn apl_join_and_guard_both_park_until_station_event() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n}\nthread parent {\n  AVInt child_id = 0\n  start depot\n  child_id = threads::spawn(\"child\")\n  threads::join(child_id)\n  out \"P\"\n}\nthread child {\n  start depot\n  go inbox when ready == true\n  out \"C\"\n}"
        ).unwrap();
        let report = run_thread_program_report_with_arguments(&program, vec![], &[], 1).unwrap();
        assert!(report.waits.iter().any(|wait| wait.contains("waits for train `child`")));
        assert!(report.waits.iter().any(|wait| wait.contains("waits for `inbox`")));
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        session.spawn_train(plans.remove(0), vec![]).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Parked);
        assert_eq!(session.join_waits().len(), 1);
        assert_eq!(session.parked_train_details().len(), 3);
        session.set_station_field("inbox", "ready", AstValue::Bool(true)).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_output().unwrap().unwrap().stdout, "P");
    }

    #[test]
    fn apl_pipeline_moves_list_ownership_with_guard_and_join() {
        let source = include_str!("../../../examples/threads_pipeline.apl");
        let program = apl_parser::parse_program(source).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "joined\nB\nA\n");
    }

    #[test]
    fn train_checker_rejects_known_secret_control_flow() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread leak {\n  SASVInt hidden = 1\n  start depot\n  if hidden == 1 {\n    out \"leak\"\n  }\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message))
            if message.contains("secret-dependent train control flow denied")));
    }

    #[test]
    fn apl_train_rejects_unknown_spawn_target() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  start depot\n  threads::spawn(\"missing\")\n}"
        ).unwrap();
        assert!(matches!(run_thread_program(&program, vec![], 1), Err(RuntimeError::Message(message))
            if message.contains("unknown thread `missing`")));
        let nested = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  start depot\n  if true {\n    threads::spawn(\"missing\")\n  }\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&nested), Err(RuntimeError::Message(message))
            if message.contains("unknown thread `missing`")));
    }

    #[test]
    fn apl_spawned_child_parks_and_resumes_after_station_event() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n}\nthread launcher {\n  start depot\n  threads::spawn(\"consumer\")\n}\nthread consumer {\n  start depot\n  go inbox when ready == true\n  out \"ok\"\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        session.spawn_train(plans.remove(0), vec![]).unwrap();
        assert_eq!(session.run_workers(2).unwrap(), PoolRun::Parked);
        assert_eq!(session.parked_trains(), vec![
            ("consumer".to_owned(), "inbox".to_owned()),
            ("consumer".to_owned(), "inbox".to_owned()),
        ]);
        let parked = session.parked_train_details();
        assert_eq!(parked.len(), 2);
        assert_ne!(parked[0].0, parked[1].0);
        session.set_station_field("inbox", "ready", AstValue::Bool(true)).unwrap();
        assert_eq!(session.run_workers(2).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_all_output().unwrap().stdout, "okok");
    }

    #[test]
    fn host_cancels_spawned_train_by_public_id_without_stopping_another_instance() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n}\nthread launcher {\n  start depot\n  out threads::spawn(\"consumer\")\n}\nthread consumer {\n  AVInt cargo = 42\n  start depot\n  go inbox when ready == true\n  out \"ok\"\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        session.spawn_train(plans.remove(0), vec![]).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Parked);
        let handle: i64 = session.take_output().unwrap().unwrap().stdout.parse().unwrap();
        let spawned_id = session.train_id_for_handle(handle).unwrap();
        assert!(matches!(session.train_state_for_handle(handle).unwrap(), TrainState::Queued(_)));
        assert_eq!(session.parked_train_details().len(), 2);

        session.cancel_train_handle(handle).unwrap();
        assert_eq!(session.train_state_for_handle(handle).unwrap(), TrainState::Cancelled);
        assert_eq!(session.cancelled_train_details(), vec![(spawned_id, "consumer".to_owned())]);
        let baggage = session.recover_cancelled_baggage_handle(handle).unwrap().unwrap();
        assert_eq!(baggage.train_name(), "consumer");
        assert!(session.recover_cancelled_baggage_handle(handle).unwrap().is_none());
        assert_eq!(session.train_state_for_handle(handle).unwrap(), TrainState::Cancelled);
        assert!(matches!(session.train_state_for_handle(0), Err(RuntimeError::Message(message))
            if message.contains("unknown train ID `0`")));
        assert!(matches!(session.cancel_train_handle(0), Err(RuntimeError::Message(message))
            if message.contains("unknown train ID `0`")));
        session.set_station_field("inbox", "ready", AstValue::Bool(true)).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_completed_output().unwrap().stdout, "ok");
    }

    #[test]
    fn apl_train_cannot_spawn_from_secret_name() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread parent {\n  ASVStr target = \"child\"\n  start depot\n  threads::spawn(target)\n}\nthread child {\n  start depot\n  out \"C\"\n}"
        ).unwrap();
        assert!(matches!(run_thread_program(&program, vec![], 1), Err(RuntimeError::Message(message))
            if message.contains("threads::spawn name must be public")));
    }

    #[test]
    fn failed_train_cargo_can_be_recovered_without_losing_ownership() {
        let program = apl_parser::parse_program(
            "station source {\n  write List message = [\"hello\"]\n}\nstation rescue {\n  write List saved = []\n}\nthread courier {\n  List cargo = []\n  start source\n  threads::clear(cargo)\n  threads::take(cargo, message)\n  fail \"boom\"\n}\nthread reader {\n  start rescue\n  out saved[0]\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        let courier = session.first_train_id.unwrap();
        assert!(session.run_workers(1).is_err());
        let mut baggage = session.recover_cancelled_baggage(courier).unwrap().unwrap();
        assert_eq!(baggage.train_name(), "courier");
        assert!(matches!(session.deposit_recovered_slot(&mut baggage, "cargo", "rescue", "saved"),
            Err(RuntimeError::Message(message)) if message.contains("occupied")));
        session.clear_station_field("rescue", "saved").unwrap();
        session.deposit_recovered_slot(&mut baggage, "cargo", "rescue", "saved").unwrap();
        assert!(matches!(session.deposit_recovered_slot(&mut baggage, "cargo", "rescue", "saved"),
            Err(RuntimeError::Message(message)) if message.contains("empty")));
        assert!(session.recover_cancelled_baggage(courier).unwrap().is_none());
        let reader = session.spawn_train(plans.remove(0), vec![]).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        assert_eq!(session.take_output_for(reader).unwrap().unwrap().stdout, "hello");
    }

    #[test]
    fn train_session_reports_all_failures_after_survivor_finishes() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread first {\n  AVInt cargo = 1\n  start depot\n  fail \"first\"\n}\nthread second {\n  AVInt cargo = 2\n  start depot\n  fail \"second\"\n}\nthread survivor {\n  start depot\n  out \"ok\"\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        let second = session.spawn_train(plans.remove(0), vec![]).unwrap();
        let survivor = session.spawn_train(plans.remove(0), vec![]).unwrap();
        let report = session.run_workers_report(2).unwrap();
        assert_eq!(report.status, PoolRun::Completed);
        assert_eq!(report.errors.len(), 2);
        assert_eq!(session.cancelled_train_details().iter().map(|(_, name)| name.as_str())
            .collect::<Vec<_>>(), vec!["first", "second"]);
        assert_eq!(session.recover_cancelled_baggage(second).unwrap().unwrap().train_name(), "second");
        assert_eq!(session.take_output_for(survivor).unwrap().unwrap().stdout, "ok");
    }

    #[test]
    fn recovered_secret_cargo_keeps_its_protection() {
        let program = apl_parser::parse_program(
            "station source {\n  write List message = [\"hidden\":SASV]\n}\nstation rescue {\n  write List saved = []\n}\nthread courier {\n  List cargo = []\n  start source\n  threads::clear(cargo)\n  threads::take(cargo, message)\n  fail \"boom\"\n}\nthread reader {\n  start rescue\n  out saved[0]\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        let courier = session.first_train_id.unwrap();
        assert!(session.run_workers(1).is_err());
        let mut baggage = session.recover_cancelled_baggage(courier).unwrap().unwrap();
        session.clear_station_field("rescue", "saved").unwrap();
        session.deposit_recovered_slot(&mut baggage, "cargo", "rescue", "saved").unwrap();
        session.spawn_train(plans.remove(0), vec![]).unwrap();
        let result = session.run_workers(1);
        assert!(matches!(&result, Err(RuntimeError::Message(message))
            if message.contains("refusing to output secret value")), "{result:?}");
    }

    #[test]
    fn host_can_cancel_parked_apl_train_and_recover_its_private_state() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n}\nthread courier {\n  AVInt cargo = 42\n  start depot\n  go inbox when ready == true\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        let id = session.first_train_id.unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Parked);
        session.cancel_train(id).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        let baggage = session.recover_cancelled_baggage(id).unwrap().unwrap();
        assert_eq!(baggage.train_name(), "courier");
        assert!(session.recover_cancelled_baggage(id).unwrap().is_none());
    }

    #[test]
    fn apl_train_can_call_user_function() {
        let program = apl_parser::parse_program(
            "func anys VTime twice(anys VTime value) {\n  return value * 2\n}\nstation depot {\n}\nthread worker {\n  AVInt value = 21\n  start depot\n  out twice(value)\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "42");
    }

    #[test]
    fn thread_program_runs_after_ir_roundtrip() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n  write AVBool ready = false\n  write AVInt value = 0\n}\nthread consumer {\n  start depot\n  go inbox when ready == true\n  out value\n}\nthread producer {\n  start inbox\n  value = 42\n  ready = true\n}"
        ).unwrap();
        let bytes = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes(&bytes, vec![]).unwrap().stdout, "42");
        assert_eq!(run_ir_bytes_with_arguments(&bytes, vec![], &[]).unwrap().stdout, "42");
    }

    #[test]
    fn thread_program_ir_reads_numbered_input_flags() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread worker {\n  AVInt value = input\n  start depot\n  out value\n}"
        ).unwrap();
        let bytes = apl_ir::encode_program(&program).unwrap();
        let arguments = ["-1".to_owned(), "42".to_owned()];
        assert_eq!(run_thread_program_with_arguments(&program, vec![], &arguments, 1).unwrap().stdout, "42");
        assert_eq!(run_ir_bytes_with_arguments(&bytes, vec![], &arguments).unwrap().stdout, "42");
    }

    #[test]
    fn named_input_coexists_with_numbered_input_and_survives_ir_roundtrip() {
        let program = apl_parser::parse_program(
            "AVInt std::main() {\n  AVInt value = input sell\n  AVStr other = input\n  out value\n  out \"|\"\n  out other\n  return 0\n}"
        ).unwrap();
        let arguments = ["-1".to_owned(), "stdin".to_owned(), "-sell".to_owned(), "1234".to_owned()];
        assert_eq!(run_program_with_arguments(&program, vec![], &arguments).unwrap().stdout, "1234|stdin");
        let bytes = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes_with_arguments(&bytes, vec![], &arguments).unwrap().stdout, "1234|stdin");
        assert!(parse_numbered_input_arguments(&["-sell".to_owned(), "1".to_owned(), "-sell".to_owned(), "2".to_owned()])
            .unwrap_err().contains("duplicate input flag `-sell`"));
    }

    #[test]
    fn thread_program_ir_reads_named_input_flag() {
        let program = apl_parser::parse_program(
            "station depot {\n}\nthread worker {\n  AVInt value = input sell\n  start depot\n  out value\n}"
        ).unwrap();
        let arguments = ["-sell".to_owned(), "42".to_owned()];
        assert_eq!(run_thread_program_with_arguments(&program, vec![], &arguments, 1).unwrap().stdout, "42");
        let bytes = apl_ir::encode_program(&program).unwrap();
        assert_eq!(run_ir_bytes_with_arguments(&bytes, vec![], &arguments).unwrap().stdout, "42");
    }

    #[test]
    fn apl_train_helper_cannot_reach_station_field_directly() {
        let program = apl_parser::parse_program(
            "func anys VTime peek() {\n  return shared\n}\nstation depot {\n  read AVInt shared = 7\n}\nthread worker {\n  start depot\n  out peek()\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message)) if message.contains("cannot access station fields")));
    }

    #[test]
    fn apl_list_cargo_moves_between_stations_without_copying_contents() {
        let program = apl_parser::parse_program(
            "station source {\n  write List message = [\"hello\"]\n  links sink\n}\nstation sink {\n  write List received = []\n}\nthread courier {\n  List cargo = []\n  start source\n  threads::clear(cargo)\n  threads::take(cargo, message)\n  go sink\n  threads::clear(received)\n  threads::put(cargo, received)\n  out received[0]\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        let source = session.station_id("source").unwrap();
        let original = session.engine.with_free_station(source, |station| {
            let RuntimeData::List(items) = &station.lists["message"].data else { unreachable!() };
            Arc::as_ptr(items) as usize
        }).unwrap();
        assert_eq!(session.run_workers(1).unwrap(), PoolRun::Completed);
        let sink = session.station_id("sink").unwrap();
        let delivered = session.engine.with_free_station(sink, |station| {
            let RuntimeData::List(items) = &station.lists["received"].data else { unreachable!() };
            Arc::as_ptr(items) as usize
        }).unwrap();
        assert_eq!(original, delivered);
        assert_eq!(session.take_output().unwrap().unwrap().stdout, "hello");
    }

    #[test]
    fn failed_apl_put_keeps_station_value_and_owned_cargo() {
        let program = apl_parser::parse_program(
            "station source {\n  write List message = [1]\n  links sink\n}\nstation sink {\n  write List received = [2]\n}\nthread courier {\n  List cargo = []\n  start source\n  threads::clear(cargo)\n  threads::take(cargo, message)\n  go sink\n  threads::put(cargo, received)\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        assert!(matches!(session.run_workers(1), Err(RuntimeError::Message(message)) if message.contains("occupied")));
        let sink = session.station_id("sink").unwrap();
        let received = session.engine.with_free_station(sink, |station| station.lists["received"].clone()).unwrap();
        let RuntimeData::List(received) = received.data else { unreachable!() };
        assert_eq!(received[0].data, RuntimeData::Int(2));
        let train = session.first_train_id.unwrap();
        let baggage = session.engine.recover_cancelled_baggage(train).unwrap().unwrap();
        let RuntimeData::List(cargo) = &baggage.runtime.lists["cargo"].data else { unreachable!() };
        assert_eq!(cargo[0].data, RuntimeData::Int(1));
    }

    #[test]
    fn apl_train_copies_read_only_scalar_without_consuming_station_field() {
        let program = apl_parser::parse_program(
            "station inbox {\n  read AVStr message = \"hello\"\n}\nthread reader {\n  AVStr cargo = NONE\n  start inbox\n  threads::copy(cargo, message)\n  out cargo\n  out message\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "hellohello");
    }

    #[test]
    fn apl_train_snapshot_publishes_scalar_without_consuming_private_slot() {
        let program = apl_parser::parse_program(
            "station inbox {\n  write AVStr published = NONE\n}\nthread publisher {\n  AVStr cargo = \"before\"\n  start inbox\n  threads::snapshot(cargo, published)\n  cargo = \"after\"\n  out published\n  out \"/\"\n  out cargo\n}"
        ).unwrap();
        assert_eq!(run_thread_program(&program, vec![], 1).unwrap().stdout, "before/after");
    }

    #[test]
    fn apl_train_snapshot_failure_preserves_both_slots() {
        let program = apl_parser::parse_program(
            "station inbox {\n  write AVInt published = 7\n}\nthread publisher {\n  AVInt cargo = 42\n  start inbox\n  threads::snapshot(cargo, published)\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let plan = plans.remove(0);
        let mut runtime = Runtime::new(vec![]);
        runtime.program = Some(ProgramHandle::Shared(plan.shared_program()));
        assert!(matches!(runtime.exec_active_block(plan.fields).unwrap(), Flow::None));
        let mut station = TrainStationStorage::initialize(&stations[0]).unwrap();
        assert!(matches!(execute_train_segment(&mut runtime, &mut station, plan.segments[0].body),
            Err(RuntimeError::Message(message)) if message.contains("occupied")));
        assert_eq!(runtime.absolute["cargo"].current.data, RuntimeData::Int(42));
        assert_eq!(station.absolute["published"].current.data, RuntimeData::Int(7));
    }

    #[test]
    fn apl_train_snapshot_rejects_secret_downgrade_and_read_only_field() {
        let secret = apl_parser::parse_program(
            "station inbox {\n  write AVInt published = NONE\n}\nthread publisher {\n  ASVInt cargo = 42\n  start inbox\n  threads::snapshot(cargo, published)\n}"
        ).unwrap();
        assert!(matches!(run_thread_program(&secret, vec![], 1), Err(RuntimeError::Message(message))
            if message.contains("refusing to downgrade protection")));
        let read_only = apl_parser::parse_program(
            "station inbox {\n  read AVInt published = NONE\n}\nthread publisher {\n  AVInt cargo = 42\n  start inbox\n  threads::snapshot(cargo, published)\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&read_only), Err(RuntimeError::Message(message))
            if message.contains("read-only")));
    }

    #[test]
    fn apl_train_copy_preserves_secrecy_contract() {
        let program = apl_parser::parse_program(
            "station inbox {\n  read ASVStr message = \"hidden\"\n}\nthread reader {\n  AVStr cargo = NONE\n  start inbox\n  threads::copy(cargo, message)\n}"
        ).unwrap();
        assert!(matches!(run_thread_program(&program, vec![], 1), Err(RuntimeError::Message(message))
            if message.contains("refusing to downgrade protection")));
    }

    #[test]
    fn thread_checker_rejects_reversed_transfer_slots_inside_branch() {
        let program = apl_parser::parse_program(
            "station inbox {\n  write AVInt value = 1\n}\nthread reader {\n  AVInt cargo = NONE\n  start inbox\n  if true {\n    threads::copy(value, cargo)\n  }\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message))
            if message.contains("private first slot")));
    }

    #[test]
    fn apl_train_rejects_raw_descriptor_inside_list_cargo() {
        let program = apl_parser::parse_program(
            "station source {\n  write List message = [[\"APL_PTR_1\", 1, 0, \"loaded\"]]\n}\nthread courier {\n  List cargo = []\n  start source\n  threads::clear(cargo)\n  threads::take(cargo, message)\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        assert!(matches!(session.run_workers(1), Err(RuntimeError::Message(message)) if message.contains("non-transferable identity")));
        let source = session.station_id("source").unwrap();
        let retained = session.engine.with_free_station(source, |station| station.lists["message"].clone()).unwrap();
        assert!(matches!(retained.data, RuntimeData::List(_)));
        let train = session.first_train_id.unwrap();
        let baggage = session.engine.recover_cancelled_baggage(train).unwrap().unwrap();
        assert!(matches!(baggage.runtime.lists["cargo"].data, RuntimeData::None));
    }

    #[test]
    fn apl_cargo_transfer_preserves_secret_protection() {
        let program = apl_parser::parse_program(
            "station source {\n  write List message = [\"hidden\":SASV]\n  links sink\n}\nstation sink {\n  write List received = []\n}\nthread courier {\n  List cargo = []\n  start source\n  threads::clear(cargo)\n  threads::take(cargo, message)\n  go sink\n  threads::clear(received)\n  threads::put(cargo, received)\n  out received[0]\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        assert!(matches!(session.run_workers(1), Err(RuntimeError::Message(message)) if message.contains("Secret") || message.contains("secret")));
        let sink = session.station_id("sink").unwrap();
        let protection = session.engine.with_free_station(sink, |station| station.lists["received"].effective_protection()).unwrap();
        assert_eq!(protection, ProtectionLevel::Sasv);
    }

    #[test]
    fn apl_scalar_transfer_rejects_wrong_destination_type_without_losing_cargo() {
        let program = apl_parser::parse_program(
            "station source {\n  write AVInt value = 5\n  links sink\n}\nstation sink {\n  write AVStr received = NONE\n}\nthread courier {\n  AVInt cargo = NONE\n  start source\n  threads::take(cargo, value)\n  go sink\n  threads::put(cargo, received)\n}"
        ).unwrap();
        let (stations, mut plans) = compile_thread_program(&program).unwrap();
        let mut session = TrainSession::new(plans.remove(0), &stations, vec![]).unwrap();
        assert!(matches!(session.run_workers(1), Err(RuntimeError::Message(message)) if message.contains("wrong type")));
        let train = session.first_train_id.unwrap();
        let baggage = session.engine.recover_cancelled_baggage(train).unwrap().unwrap();
        assert_eq!(baggage.runtime.absolute["cargo"].current.data, RuntimeData::Int(5));
        let sink = session.station_id("sink").unwrap();
        let received = session.engine.with_free_station(sink, |station| station.absolute["received"].current.clone()).unwrap();
        assert!(matches!(received.data, RuntimeData::None));
    }

    #[test]
    fn train_guard_rejects_calls_before_scheduling() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  go inbox when std::len([1]) > 0\n}"
        ).unwrap();
        let stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let thread = program.statements.iter().find_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).unwrap();
        assert!(matches!(compile_train_plan(thread, &stations), Err(RuntimeError::Message(message)) if message.contains("pure expression")));
    }

    #[test]
    fn train_guard_cannot_read_departed_station() {
        let program = apl_parser::parse_program(
            "station depot {\n  read AVBool old_ready = true\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  go inbox when old_ready\n}"
        ).unwrap();
        let stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let thread = program.statements.iter().find_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).unwrap();
        assert!(matches!(compile_train_plan(thread, &stations), Err(RuntimeError::Message(message)) if message.contains("destination")));
    }

    #[test]
    fn train_body_cannot_read_another_stations_field() {
        let program = apl_parser::parse_program(
            "station depot {\n  read AVInt value = 7\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  start depot\n  go inbox\n  if true {\n    out value\n  }\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message)) if message.contains("owning station")));
    }

    #[test]
    fn read_only_station_field_survives_failed_train() {
        let program = apl_parser::parse_program(
            "station depot {\n  read AVInt value = 7\n}\nthread bad {\n  start depot\n  value = 8\n}"
        ).unwrap();
        let stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let thread = program.statements.iter().find_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).unwrap();
        assert!(matches!(compile_train_plan(thread, &stations), Err(RuntimeError::Message(message)) if message.contains("read-only")));
        let mut permissive = stations.clone();
        permissive[0].fields[0].access = StationAccess::Write;
        let plan = compile_train_plan(thread, &permissive).unwrap();
        let mut session = TrainSession::new(plan, &stations, vec![]).unwrap();
        assert!(matches!(session.run_workers(1), Err(RuntimeError::Message(message)) if message.contains("read-only")));
        let depot = session.station_id("depot").unwrap();
        let value = session.engine.with_free_station(depot, |station| station.absolute["value"].current.data.clone()).unwrap();
        assert_eq!(value, RuntimeData::Int(7));
    }

    #[test]
    fn read_only_station_list_rolls_back_builtin_mutation() {
        let program = apl_parser::parse_program(
            "station depot {\n  read List values = [1]\n}\nthread bad {\n  start depot\n  std::del(values, 0)\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message)) if message.contains("read-only")));
        let mut stations: Vec<_> = program.statements.iter().filter_map(|statement| {
            if let Statement::StationDecl(station) = statement { Some(station.clone()) } else { None }
        }).collect();
        let thread = program.statements.iter().find_map(|statement| {
            if let Statement::ThreadDecl(thread) = statement { Some(thread) } else { None }
        }).unwrap();
        let original_stations = stations.clone();
        stations[0].fields[0].access = StationAccess::Write;
        let plan = compile_train_plan(thread, &stations).unwrap();
        let mut session = TrainSession::new(plan, &original_stations, vec![]).unwrap();
        assert!(matches!(session.run_workers(1), Err(RuntimeError::Message(message)) if message.contains("read-only")));
        let depot = session.station_id("depot").unwrap();
        let value = session.engine.with_free_station(depot, |station| station.lists["values"].clone()).unwrap();
        let RuntimeData::List(items) = value.data else { unreachable!() };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].data, RuntimeData::Int(1));
    }

    #[test]
    fn read_only_snapshot_accepts_unchanged_nan_and_detects_list_replacement() {
        let nan = RuntimeValue::new(RuntimeData::Float(f64::NAN), ProtectionLevel::Av);
        assert!(train_value_unchanged(&nan, &nan.clone()));

        let previous = RuntimeValue::list(vec![RuntimeValue::from_ast(AstValue::Int(1))]);
        let mut changed = previous.clone();
        let RuntimeData::List(items) = &mut changed.data else { unreachable!() };
        Arc::make_mut(items).push(RuntimeValue::from_ast(AstValue::Int(2)));
        assert!(!train_value_unchanged(&changed, &previous));
    }

    #[test]
    fn secret_guard_rejected_before_scheduling() {
        let program = apl_parser::parse_program(
            "station depot {\n  links inbox\n}\nstation inbox {\n}\nthread courier {\n  SASVBool flag = true\n  start depot\n  go inbox when flag\n  out \"leaked\"\n}"
        ).unwrap();
        assert!(matches!(compile_thread_program(&program), Err(RuntimeError::Message(message)) if message.contains("ASV or SASV")));
    }

    #[test]
    fn runtime_list_can_move_between_workers_without_mutable_aliasing() {
        fn require_send_sync<T: Send + Sync>() {}
        require_send_sync::<RuntimeValue>();

        let original = RuntimeValue::list(vec![RuntimeValue::from_ast(AstValue::Int(1))]);
        let worker_copy = original.clone();
        let changed = std::thread::spawn(move || {
            let mut value = worker_copy;
            let RuntimeData::List(ref mut items) = value.data else { unreachable!() };
            Arc::make_mut(items).push(RuntimeValue::from_ast(AstValue::Int(2)));
            value
        }).join().unwrap();
        let RuntimeData::List(original_items) = original.data else { unreachable!() };
        let RuntimeData::List(changed_items) = changed.data else { unreachable!() };
        assert_eq!(original_items.len(), 1);
        assert_eq!(changed_items.len(), 2);
    }

    #[test]
    fn vm_list_moves_through_parked_train_without_copying_contents() {
        let list = RuntimeValue::list(vec![
            RuntimeValue::from_ast(AstValue::Int(1)),
            RuntimeValue::from_ast(AstValue::Int(2)),
        ]);
        let RuntimeData::List(items) = &list.data else { unreachable!() };
        let original_address = Arc::as_ptr(items) as usize;
        let delivered = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut engine = Engine::<Slot<RuntimeValue>, Slot<RuntimeValue>>::new();
        let depot = engine.add_station(Slot::empty()).unwrap();
        let inbox = engine.add_station(Slot::empty()).unwrap();
        engine.connect(depot, inbox).unwrap();

        let delivered_by_consumer = Arc::clone(&delivered);
        engine.spawn(
            inbox,
            Slot::empty(),
            Some(Box::new(|_, station| Ok(station.get().is_some()))),
            move |cargo, station| {
                cargo.move_from(station, |_| true).unwrap();
                let RuntimeData::List(items) = &cargo.get().unwrap().data else { unreachable!() };
                assert_eq!(Arc::as_ptr(items) as usize, original_address);
                assert_eq!(items.len(), 2);
                delivered_by_consumer.store(true, std::sync::atomic::Ordering::SeqCst);
                TrainStep::Finish
            },
        ).unwrap();

        let mut moved = false;
        engine.spawn(depot, Slot::occupied(list), None, move |cargo, station| {
            if !moved {
                moved = true;
                TrainStep::Move { destination: inbox, guard: None }
            } else {
                station.move_from(cargo, |_| true).unwrap();
                TrainStep::Finish
            }
        }).unwrap();

        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert!(delivered.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn timer_accumulates_pauses_and_rejects_invalid_transitions() {
        let mut timer = TimerState::default();
        assert_eq!(timer.elapsed(), Ok(Duration::ZERO));
        assert_eq!(timer.stop(), Err("timer is not running"));
        assert_eq!(timer.start(), Ok(()));
        assert_eq!(timer.start(), Err("timer is already running"));

        timer.started_at = Some(Instant::now() - Duration::from_secs(2));
        timer.stop().unwrap();
        let first = timer.elapsed().unwrap();
        assert!(first >= Duration::from_secs(2));
        assert!(first < Duration::from_secs(3));
        assert_eq!(timer.elapsed(), Ok(first));

        timer.start().unwrap();
        timer.started_at = Some(Instant::now() - Duration::from_secs(3));
        timer.stop().unwrap();
        let resumed = timer.elapsed().unwrap();
        assert!(resumed >= Duration::from_secs(5));
        assert!(resumed < Duration::from_secs(6));
    }

    fn run(source: Vec<Statement>) -> Result<String, RuntimeError> {
        run_program(&Program::new(source), vec![]).map(|output| output.stdout)
    }

    fn run_source(source: &str) -> Result<String, RuntimeError> {
        let program = apl_parser::parse_program(source).unwrap();
        validate_program(&program).unwrap();
        run_program(&program, vec![]).map(|output| output.stdout)
    }

    #[test]
    fn net_tcp_connect_send_receive_and_close() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4];
            stream.read_exact(&mut request).unwrap();
            assert_eq!(&request, b"ping");
            stream.write_all(b"pong").unwrap();
        });

        let source = format!(
            "AVInt std::main() {{\n  VTime socket = std::net_connect(\"127.0.0.1\", {port})\n  std::net_send(socket, std::bytes(\"ping\"))\n  VTime response = std::net_receive(socket, 4)\n  out response\n  std::net_close(socket)\n  return 0\n}}"
        );
        let output = run_source(&source).unwrap();
        server.join().unwrap();
        assert_eq!(output, "[112, 111, 110, 103]");
    }

    #[test]
    fn dictionary_reserves_preserve_base_values_and_missing_returns_none() {
        let source = r#"dict values {
  AVInt count = 2 => 3 => 4
  AVStr label = "base"
}
out values["count"]
std::lock(values)
out values["count"]
out values["label"] == NONE
std::lock(values)
out values["count"]
std::reserve(values, "count", 5)
std::lock(values)
out values["count"]
std::unlock(values)
std::unlock(values)
std::unlock(values)
out values["count"]
std::keypl(values, "new", 6)
out values["new"]
out values["absent"] == NONE
"#;
        assert_eq!(run_source(source).unwrap(), "23true4526true");
    }

    #[test]
    fn dictionary_contract_survives_none_and_secret_values_do_not_leak() {
        let mismatch = "dict values {\n  AVInt n = 1\n}\nvalues[\"n\"] = NONE\nvalues[\"n\"] = \"wrong\"\n";
        assert!(format!("{:?}", run_source(mismatch).unwrap_err()).contains("dict value type"));
        let secret = "dict values {\n  AVInt visible = 2\n  SASVStr hidden = \"secret\"\n}\nout values[\"visible\"]\nout values[\"hidden\"]\n";
        assert!(format!("{:?}", run_source(secret).unwrap_err()).contains("refusing to output secret"));
    }

    #[test]
    fn secret_visible_red_zone_projects_only_a_public_flag() {
        let source = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    if token >= 10 {
      VISIBLE = true
    } else {
      VISIBLE = false
    }
  }
  AVBool visible = secret::READ_VISIBLE_FLAG(token)
  out visible
  return 0
}
"#;
        assert_eq!(run_source(source).unwrap(), "true");
    }

    #[test]
    fn visible_integer_uses_inclusive_static_bounds_and_timed_selection() {
        let source = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_INT(token, 0, 2) {
    TIMED_IF (token >= 10) {
      VISIBLE = 2
    } else {
      VISIBLE = 0
    }
  }
  out secret::READ_VISIBLE_INT(token)
  secret::SET_VISIBLE_NONE(token)
  secretup(token)
  return 0
}"#;
        assert_eq!(run_source(source).unwrap(), "2");
    }

    #[test]
    fn visible_integer_rejects_unbounded_or_secret_assignments() {
        for source in [
            "ASVInt token = 12\nAVInt min = 0\nAVInt std::main() {\n  secret::AUTO_VISIBLE_INT(token, min, 2) {\n    VISIBLE = 1\n  }\n  return 0\n}",
            "ASVInt token = 12\nAVInt std::main() {\n  secret::AUTO_VISIBLE_INT(token, 3, 2) {\n    VISIBLE = 2\n  }\n  return 0\n}",
            "ASVInt token = 12\nAVInt std::main() {\n  secret::AUTO_VISIBLE_INT(token, 0, 2) {\n    VISIBLE = 3\n  }\n  return 0\n}",
            "ASVInt token = 12\nAVInt std::main() {\n  secret::AUTO_VISIBLE_INT(token, 0, 12) {\n    VISIBLE = token\n  }\n  return 0\n}",
            "ASVInt token = 12\nAVInt std::main() {\n  secret::AUTO_VISIBLE_INT(token, 0, 2) {\n    VISIBLE = 1\n  }\n  out secret::READ_VISIBLE_FLAG(token)\n  return 0\n}",
            "ASVInt token = 12\nAVInt std::main() {\n  secret::AUTO_VISIBLE_INT(token, 0, 2) {\n    VISIBLE = 1\n  }\n  secretup(token)\n  return 0\n}",
        ] {
            let program = apl_parser::parse_program(source).unwrap();
            assert!(validate_program(&program).is_err(), "unexpectedly accepted: {source}");
        }
        let dynamic = r#"ASVInt token = 12
AVInt public_value = 3
AVInt std::main() {
  secret::AUTO_VISIBLE_INT(token, 0, 2) {
    VISIBLE = public_value
  }
  return 0
}"#;
        assert!(format!("{:?}", run_source(dynamic).unwrap_err()).contains("outside the declared range"));
    }

    #[test]
    fn timed_if_evaluates_all_red_zone_paths_and_selects_the_matching_flag() {
        let source = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    TIMED_IF (token >= 10) {
      VISIBLE = true
    } else {
      VISIBLE = false
    }
  }
  AVBool visible = secret::READ_VISIBLE_FLAG(token)
  out visible
  return 0
}
"#;
        assert_eq!(run_source(source).unwrap(), "true");
    }

    #[test]
    fn timed_if_selects_the_first_match_after_scanning_overlapping_conditions() {
        let source = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    TIMED_IF (token >= 0) {
      VISIBLE = true
    } else if (token >= 10) {
      VISIBLE = false
    } else {
      VISIBLE = false
    }
  }
  AVBool visible = secret::READ_VISIBLE_FLAG(token)
  out visible
  return 0
}
"#;
        assert_eq!(run_source(source).unwrap(), "true");
    }

    #[test]
    fn timed_if_rejects_an_ordinary_nested_branch() {
        let source = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    TIMED_IF (token >= 10) {
      if true {
        VISIBLE = true
      } else {
        VISIBLE = false
      }
    } else {
      VISIBLE = false
    }
  }
  return 0
}
"#;
        let program = apl_parser::parse_program(source).unwrap();
        let error = validate_program(&program).unwrap_err();
        assert!(format!("{error:?}").contains("TIMED_IF branches"));
    }

    #[test]
    fn secretup_requires_explicit_visible_projection_clear() {
        let active = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    VISIBLE = true
  }
  secretup(token)
  return 0
}
"#;
        let program = apl_parser::parse_program(active).unwrap();
        let error = validate_program(&program).unwrap_err();
        assert!(format!("{error:?}").contains("SET_VISIBLE_NONE"));

        let cleared = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    VISIBLE = true
  }
  secret::SET_VISIBLE_NONE(token)
  secretup(token)
  return 0
}
"#;
        assert_eq!(run_source(cleared).unwrap(), "");
    }

    #[test]
    fn visible_projection_clear_rejects_read_after_clear() {
        let source = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    VISIBLE = true
  }
  secret::SET_VISIBLE_NONE(token)
  AVBool visible = secret::READ_VISIBLE_FLAG(token)
  out visible
  return 0
}
"#;
        let program = apl_parser::parse_program(source).unwrap();
        assert!(format!("{:#?}", run_program(&program, vec![]).unwrap_err())
            .contains("no visible projection"));
    }

    #[test]
    fn secret_visible_red_zone_allows_match_without_fallthrough() {
        let source = r#"ASVInt token = 3
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    match token {
      case 1, 2 {
        VISIBLE = false
      }
      case 3..9 {
        VISIBLE = true
      }
      case default {
        VISIBLE = false
      }
    }
  }
  AVBool visible = secret::READ_VISIBLE_FLAG(token)
  out visible
  return 0
}
"#;
        assert_eq!(run_source(source).unwrap(), "true");
    }

    #[test]
    fn secret_visible_red_zone_rejects_secret_value_projection_and_sasv() {
        let secret_projection = r#"ASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    VISIBLE = token
  }
  return 0
}
"#;
        let program = apl_parser::parse_program(secret_projection).unwrap();
        let error = validate_program(&program).unwrap_err();
        assert!(format!("{error:?}").contains("VISIBLE must be assigned a public value"));

        let sasv_source = r#"SASVInt token = 12
AVInt std::main() {
  secret::AUTO_VISIBLE_FLAG(token) {
    VISIBLE = true
  }
  return 0
}
"#;
        let program = apl_parser::parse_program(sasv_source).unwrap();
        let error = validate_program(&program).unwrap_err();
        assert!(format!("{error:?}").contains("source must be ASV"));
    }

    #[test]
    fn ordinary_secret_control_flow_remains_rejected() {
        let source = "ASVInt token = 12\nif token > 10 {\n  out \"bad\"\n}\n";
        let program = apl_parser::parse_program(source).unwrap();
        let error = validate_program(&program).unwrap_err();
        assert!(matches!(error, apl_core::CheckError::SecretExpressionDenied(_)));
    }

    #[test]
    fn dictionary_symbolic_numeric_and_computed_keys_keep_list_indices_unchanged() {
        let source = r#"dict table {
  AVInt x = 10
}
AVStr x = "other"
table[x] = 11
table[(x)] = 12
std::keypl(table, 3, 13)
std::keypl(table, 3.5, 14)
out table[x]
out table[(x)]
out table[3]
out table[3.5]
List items = [20, 21]
AVInt index = 1
out items[index]
"#;
        assert_eq!(run_source(source).unwrap(), "1112131421");
    }

    #[test]
    fn debugger_tracks_source_stack_and_redacts_secrets() {
        let source = "ASVInt hidden = 73\nfunc anys VTime touch(anys VTime value) {\n  VTime local = value\n  return local\n}\nAVInt std::main() {\n  AVInt visible = 4\n  touch(visible)\n  return 0\n}";
        let parsed = apl_parser::parse_program_with_locations(source).unwrap();
        validate_program(&parsed.program).unwrap();
        let locations = parsed
            .locations
            .into_iter()
            .map(|location| DebugSourceLocation {
                path: location.path,
                line: location.line,
                column: location.column,
            })
            .collect::<Vec<_>>();
        let mut snapshots = Vec::new();

        let output = run_program_debug(&parsed.program, &locations, Vec::new(), |snapshot| {
            snapshots.push(snapshot.clone());
            DebugAction::Continue
        })
        .unwrap();

        assert_eq!(output.stdout, "");
        assert!(snapshots.iter().any(|snapshot| snapshot.location.line == 7));
        assert!(snapshots.iter().any(|snapshot| {
            snapshot.location.line == 3 && snapshot.call_stack.iter().any(|frame| frame == "touch")
        }));
        assert!(snapshots.iter().any(|snapshot| {
            snapshot.variables.iter().any(|variable| {
                variable.name == "hidden"
                    && variable.value == "<ASV protected>"
                    && variable.protection == ProtectionLevel::Asv
            })
        }));
        assert!(!snapshots
            .iter()
            .flat_map(|snapshot| &snapshot.variables)
            .any(|variable| variable.name == "hidden" && variable.value.contains("73")));
    }

    fn run_source_with_prelude(source: &str) -> Result<String, RuntimeError> {
        run_source_with_prelude_and_input(source, vec![])
    }

    fn run_source_with_prelude_and_input(
        source: &str,
        input: Vec<String>,
    ) -> Result<String, RuntimeError> {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .name("apl-self-hosted-runtime-test".to_owned())
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, move || {
                    run_source_with_prelude_on_current_thread(source, input)
                })
                .expect("spawn self-hosted runtime test")
                .join()
                .expect("self-hosted runtime test panicked")
        })
    }

    fn run_source_with_prelude_on_current_thread(
        source: &str,
        input: Vec<String>,
    ) -> Result<String, RuntimeError> {
        let prelude = concat!(
            include_str!("../../../std/runtime.apl"),
            "\n\n",
            include_str!("../../../std/host.apl"),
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
        let source = format!("{}\n\n{}\n", prelude.trim(), source.trim());
        let program = apl_parser::parse_program(&source).unwrap();
        validate_program(&program).unwrap();
        run_program(&program, input).map(|output| output.stdout)
    }

    fn apl_compile_outcomes(sources: &[&str]) -> Vec<String> {
        let mut input = Vec::with_capacity(sources.len() + 1);
        input.push(sources.len().to_string());
        input.extend(sources.iter().map(|source| (*source).to_owned()));

        let output = run_source_with_prelude_and_input(
            r#"
            VTime apltest.remaining = int(input)
            VTime apltest.index = 0

            while (apltest.index < apltest.remaining) (-1) {
              VTime apltest.report = bootstrap.compile_report(input)
              out get(apltest.report, 0)
              out char(0)
              apltest.index += 1
            }
            "#,
            input,
        )
        .unwrap();

        output.split_terminator('\0').map(str::to_owned).collect()
    }

    fn apl_run_outcomes(sources: &[&str]) -> Vec<(String, String)> {
        let mut input = Vec::with_capacity(sources.len() + 1);
        input.push(sources.len().to_string());
        input.extend(sources.iter().map(|source| (*source).to_owned()));

        let output = run_source_with_prelude_and_input(
            r#"
            VTime apltest.remaining = int(input)
            VTime apltest.index = 0

            while (apltest.index < apltest.remaining) (-1) {
              VTime apltest.report = bootstrap.run_report(input)
              out get(apltest.report, 0)
              out char(0)
              out join(get(apltest.report, 1), "")
              out char(0)
              apltest.index += 1
            }
            "#,
            input,
        )
        .unwrap();

        let fields = output.split_terminator('\0').collect::<Vec<_>>();
        assert_eq!(fields.len(), sources.len() * 2);
        fields
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (pair[0].to_owned(), pair[1].to_owned()))
            .collect()
    }

    fn apl_run_outcomes_with_input(cases: &[(&str, &[&str])]) -> Vec<(String, String)> {
        let mut input = Vec::new();
        input.push(cases.len().to_string());
        for (source, program_input) in cases {
            input.push((*source).to_owned());
            input.push(program_input.len().to_string());
            input.extend(program_input.iter().map(|value| (*value).to_owned()));
        }

        let output = run_source_with_prelude_and_input(
            r#"
            VTime apltest.remaining = int(input)
            VTime apltest.index = 0

            while (apltest.index < apltest.remaining) (-1) {
              VTime apltest.source = input
              VTime apltest.input_remaining = int(input)
              VTime apltest.inputs = []
              VTime apltest.input_index = 0

              while (apltest.input_index < apltest.input_remaining) (-1) {
                add(apltest.inputs, input)
                apltest.input_index += 1
              }

              VTime apltest.report = bootstrap.run_with_input_report(apltest.source, apltest.inputs)
              out get(apltest.report, 0)
              out char(0)
              out join(get(apltest.report, 1), "")
              out char(0)
              apltest.index += 1
            }
            "#,
            input,
        )
        .unwrap();

        let fields = output.split_terminator('\0').collect::<Vec<_>>();
        assert_eq!(fields.len(), cases.len() * 2);
        fields
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (pair[0].to_owned(), pair[1].to_owned()))
            .collect()
    }

    fn checked_program(source: &str) -> Program {
        let program = apl_parser::parse_program(source).unwrap();
        validate_program(&program).unwrap();
        program
    }

    fn block_ops(program: &CompiledProgram, block_id: BlockId) -> &[StatementOp] {
        let block = &program.blocks[block_id];
        &program.code[block.start..block.end]
    }

    #[test]
    fn runs_arithmetic_and_out() {
        let output = run(vec![
            Statement::VariableDecl(VariableDecl {
                kind: VariableKind::Av,
                value_type: ValueType::Int,
                name: "x".to_owned(),
                initial_value: Expression::Literal(Value::Int(1)),
            }),
            Statement::Assignment(Assignment {
                name: "x".to_owned(),
                operator: AssignmentOperator::AddAssign,
                value: Expression::Literal(Value::Int(2)),
            }),
            Statement::Out(Expression::Variable("x".to_owned())),
        ])
        .unwrap();

        assert_eq!(output, "3");
    }

    #[test]
    fn rust_and_apl_frontends_agree_on_core_source_acceptance() {
        let cases = [
            ("AVInt value = 1 \nout value", true),
            ("func anys VTime halt() { \nstop \n} \nout 1", true),
            ("out 1 \nstop \nout 2", true),
            ("VTime value = [1, 2][0] \nout value", true),
            ("AVStr value = \"line\\nquote=\\\"\" \nout value", true),
            ("out 1 out 2", false),
            ("func anys VTime work() { return 1 }", false),
            ("func anys VTime work() {\n  return 1\n}\nout work()", true),
            ("AVInt value =", false),
            ("AVFloat value = 1.", false),
            ("func anys VTime pair(anys VTime left right) {\n  return left\n}", false),
            ("List values = [1 2]", false),
            ("out \"bad\\q\"", false),
            ("if true { \nout 1", false),
            ("break", false),
            ("return 1", false),
            ("AVInt value = 1 \nout missing", false),
            ("VTime value = 1 \nvalue = str(value) \nout value", true),
            ("out len([1, 2, 3])", true),
            (
                "List values = [1] \nset(values, -1, 2) \nout values[0]",
                true,
            ),
            ("List values = [1] \nset(values, true, 2)", false),
            (
                "List values = [1] \nVTime result = set(values, 0, 2)",
                false,
            ),
            ("out len(1)", false),
            ("out pow(2)", false),
            ("AVInt value = 7 % 3 \nout value", true),
            ("AVInt value = 7 % 3.0", false),
            ("AVStr value = \"x\" \nvalue %= 2", false),
            ("AVInt value = true", false),
            ("ASVInt hidden = 1 \nout hidden", false),
            ("while true (-2) {\n  break\n}", false),
            ("func anys VTime same(anys VTime value, anys VTime value) { \nreturn value \n}", false),
            ("out missing()", false),
            (
                "func anys VTime touch(anys VTime value) { \nreturn value \n} \ntouch(42) \nout 1",
                true,
            ),
            ("include >> base \nout 1", true),
            ("exclude \"len\" << base \nout 1", true),
            ("exclude \"len\" << base \nout len([1])", false),
            (
                "exclude \"set\" << base \nList values = [1] \nset(values, 0, 2)",
                false,
            ),
            (
                "exclude \"pick\" << base \npick(\"A\"): item { \nout item \n}",
                false,
            ),
            ("include >> math \nout 1", false),
            ("exclude \"missing\" << base \nout 1", false),
            ("include >> base \ninclude >> base \nout 1", false),
            (
                "exclude \"len\" << base \nexclude \"len\" << base \nout 1",
                false,
            ),
            ("if true { \ninclude >> base \n}", false),
        ];
        let sources = cases.iter().map(|(source, _)| *source).collect::<Vec<_>>();
        let apl_outcomes = apl_compile_outcomes(&sources);

        assert_eq!(apl_outcomes.len(), cases.len());
        for ((source, expected), apl_status) in cases.iter().zip(apl_outcomes) {
            let rust_accepts = apl_parser::parse_program(source)
                .ok()
                .and_then(|program| validate_program(&program).ok())
                .is_some();
            let apl_accepts = apl_status == "OK";

            assert_eq!(
                rust_accepts, *expected,
                "unexpected Rust result for `{source}`"
            );
            assert_eq!(
                apl_accepts, *expected,
                "unexpected APL result for `{source}`"
            );
        }
    }

    #[test]
    fn source_runtime_apl_frontend_enforces_base_composition_prelude() {
        let output = run_source_with_prelude(
            r#"
            VTime quote = char(34)
            VTime ok_source = "include >> base \nexclude \"pick\" << base \nout 42"
            VTime excluded_source = "exclude \"len\" << base \nout len([1])"
            VTime unknown_source = "include >> math \nout 1"
            VTime nested_source = "if true { \ninclude >> base \n}"
            VTime ok_report = bootstrap.compile_report(ok_source)
            VTime excluded_report = bootstrap.compile_report(excluded_source)
            VTime unknown_report = bootstrap.compile_report(unknown_source)
            VTime nested_report = bootstrap.compile_report(nested_source)

            out get(ok_report, 0)
            out len(get(ok_report, 1))
            out ir.opcode(get(get(ok_report, 1), 0))
            out get(excluded_report, 0)
            out get(excluded_report, 1)
            out get(unknown_report, 0)
            out get(unknown_report, 1)
            out get(nested_report, 0)
            out get(nested_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OK1OUTFAILsemantic error at 2:1: excluded symbol `len` from library `base`FAILsemantic error at 1:1: unknown library `math`FAILsemantic error at 2:1: composition directive must be top-level"
        );
    }

    #[test]
    fn rust_and_apl_runtimes_agree_on_core_public_programs() {
        let cases = [
            ("arithmetic", "out (2 + 3) * 4", "OK", "20"),
            (
                "remainder",
                "AVInt value = 17 \nvalue %= 5 \nout 2 + 10 % 4 * 3 \nout value \nout -17 % 5 \nout 2 ** 5 % 5",
                "OK",
                "82-22",
            ),
            ("float", "AVFloat value = -1.5 \nout value", "OK", "-1.5"),
            (
                "escapes",
                r#"out "line\nquote=\" slash=\\ tab=\t""#,
                "OK",
                "line\nquote=\" slash=\\ tab=\t",
            ),
            (
                "function",
                "func anys VTime double(anys VTime value) { \nreturn value * 2 \n} \nout double(21)",
                "OK",
                "42",
            ),
            (
                "while",
                "AVInt value = 0 \nwhile (value < 4) (10) { \nvalue += 1 \n} \nout value",
                "OK",
                "4",
            ),
            ("pick", r#"pick("APL"): item {
out item
}"#, "OK", "APL"),
            (
                "nested index",
                "List matrix = [[1, 2], [3, 4]] \nout matrix[1][0]",
                "OK",
                "3",
            ),
            (
                "reverse slice",
                r#"AVStr value = "APL"
out value[::-1]"#,
                "OK",
                "LPA",
            ),
            (
                "conversions",
                r#"out int("42")
out str(true)
out bool(0)"#,
                "OK",
                "42trueNONE",
            ),
            ("logical", "out (3 < 4) and (4 != 5)", "OK", "true"),
            (
                "self",
                "AVInt value = 1 \nout value =self= \nvalue += 1 \nout value =self=",
                "OK",
                "truefalse",
            ),
            ("none", "VTime value = NONE \nout value", "OK", "NONE"),
            (
                "list mutation",
                "List values = [1, 2] \nadd(values, 3) \nout pop(values) \nout len(values)",
                "OK",
                "32",
            ),
            (
                "list replacement",
                "List values = [1, 2, 3] \nset(values, 0, 9) \nset(values, ^1, 7) \nout values[0] \nout values[2] \nout len(values)",
                "OK",
                "973",
            ),
            (
                "info",
                r#"SASVStr key = "raw"
AVStr typ = ""
AVStr level = ""
typ, level = info(key)
out typ
out level"#,
                "OK",
                "StrSASV",
            ),
            (
                "bare stop",
                r#"out "before"
if true {
stop
}
out "after""#,
                "STOP",
                "before",
            ),
            (
                "if else-if",
                "AVInt value = 2 \nif value == 1 { \nout 1 \n} else if value == 2 { \nout 2 \n} else { \nout 3 \n}",
                "OK",
                "2",
            ),
            (
                "while limit",
                "AVInt value = 0 \nwhile (true) (3) { \nvalue += 1 \n} \nout value",
                "OK",
                "3",
            ),
            (
                "continue \nand break",
                "AVInt value = 0 \nwhile (value < 10) (20) { \nvalue += 1 \nif value == 2 { \ncontinue \n} \nif value == 4 { \nbreak \n} \nout value \n} \nout value",
                "OK",
                "134",
            ),
            (
                "builtins",
                r#"out len("APL")
out get([7], 0)
out join(split("a,b", ","), "-")
out contains("apl", "p")
out ord("A")
out char(66)
out pow(2, 5)"#,
                "OK",
                "37a-btrue65B32",
            ),
            (
                "slices",
                r#"out "abcdef"[1:5:2]
out [1, 2, 3][^1]"#,
                "OK",
                "bd3",
            ),
            (
                "bytes and json",
                r#"out bytes("AB")
out json("42")"#,
                "OK",
                "[65, 66]42",
            ),
            (
                "list rendering",
                r#"out [1, "x", true, NONE]"#,
                "OK",
                "[1, x, true, NONE]",
            ),
            (
                "nested functions",
                "func anys VTime add_one(anys VTime value) { \nreturn value + 1 \n} \nfunc anys VTime twice(anys VTime value) { \nreturn add_one(add_one(value)) \n} \nout twice(40)",
                "OK",
                "42",
            ),
            (
                "nested scope",
                "AVInt value = 1 \nif true { \nVTime amount = 2 \nvalue += amount \n} \nout value",
                "OK",
                "3",
            ),
            (
                "base composition",
                "include >> base \nexclude \"len\" << base \nout 42",
                "OK",
                "42",
            ),
        ];
        let sources = cases
            .iter()
            .map(|(_, source, _, _)| *source)
            .collect::<Vec<_>>();
        let apl_outcomes = apl_run_outcomes(&sources);
        assert_eq!(apl_outcomes.len(), cases.len());
        for ((name, source, expected_status, expected_output), (apl_status, apl_output)) in
            cases.iter().zip(apl_outcomes)
        {
            let program = apl_parser::parse_program(source).unwrap();
            validate_program(&program).unwrap();
            let rust_output = run_program(&program, vec![]).unwrap().stdout;

            assert_eq!(rust_output, *expected_output, "Rust output for {name}");
            assert_eq!(apl_status, *expected_status, "APL status for {name}");
            assert_eq!(apl_output, *expected_output, "APL output for {name}");
        }
    }

    #[test]
    fn rust_and_apl_runtimes_agree_on_input_programs() {
        let cases: [(&str, &[&str], &str); 6] = [
            ("VTime value = input \nout value", &["hello"], "hello"),
            (
                "AVInt whole = input \nAVFloat ratio = input \nAVBool flag = input \nAVStr text = input \nout whole \nout ratio \nout flag \nout text",
                &["42", "2.5", "true", "abc"],
                "422.5trueabc",
            ),
            (
                "AVInt whole = input \nAVFloat ratio = input \nAVBool flag = input \nout whole \nout ratio \nout flag",
                &["bad", "bad", "0"],
                "NONENONENONE",
            ),
            (
                r#"VTime first = input
VTime second = input
out first
out "|"
out second"#,
                &["only"],
                "only|NONE",
            ),
            (
                r#"ASVStr hidden = secret input
AVStr typ = ""
AVStr level = ""
typ, level = info(hidden)
out typ
out level"#,
                &["hidden"],
                "StrASV",
            ),
            (
                "func anys VTime read() { \nreturn input \n} \nout read() \nout input",
                &["A", "B"],
                "AB",
            ),
        ];
        let apl_cases = cases
            .iter()
            .map(|(source, input, _)| (*source, *input))
            .collect::<Vec<_>>();
        let apl_outcomes = apl_run_outcomes_with_input(&apl_cases);

        assert_eq!(apl_outcomes.len(), cases.len());
        for ((source, input, expected_output), (apl_status, apl_output)) in
            cases.iter().zip(apl_outcomes)
        {
            let program = apl_parser::parse_program(source).unwrap();
            validate_program(&program).unwrap();
            let rust_output = run_program(
                &program,
                input.iter().map(|value| (*value).to_owned()).collect(),
            )
            .unwrap()
            .stdout;

            assert_eq!(rust_output, *expected_output, "Rust output for `{source}`");
            assert_eq!(apl_status, "OK", "APL status for `{source}`");
            assert_eq!(apl_output, *expected_output, "APL output for `{source}`");
        }
    }

    #[test]
    fn integer_overflow_is_a_runtime_error() {
        let binary_cases = [
            (i64::MAX, BinaryOperator::Add, 1, "integer overflow in add"),
            (i64::MIN, BinaryOperator::Sub, 1, "integer overflow in sub"),
            (i64::MAX, BinaryOperator::Mul, 2, "integer overflow in mul"),
            (i64::MIN, BinaryOperator::Div, -1, "integer overflow in div"),
        ];

        for (left, operator, right, message) in binary_cases {
            let expression = Expression::Binary {
                left: Box::new(Expression::Literal(Value::Int(left))),
                operator,
                right: Box::new(Expression::Literal(Value::Int(right))),
            };
            assert_eq!(
                run(vec![Statement::Out(expression)]),
                Err(RuntimeError::Message(message.to_owned()))
            );
        }

        let negation = Expression::Unary {
            operator: UnaryOperator::Negate,
            expression: Box::new(Expression::Literal(Value::Int(i64::MIN))),
        };
        assert_eq!(
            run(vec![Statement::Out(negation)]),
            Err(RuntimeError::Message(
                "integer overflow in negate".to_owned()
            ))
        );
    }

    #[test]
    fn integer_division_by_zero_remains_a_runtime_error() {
        let expression = Expression::Binary {
            left: Box::new(Expression::Literal(Value::Int(1))),
            operator: BinaryOperator::Div,
            right: Box::new(Expression::Literal(Value::Int(0))),
        };

        assert_eq!(
            run(vec![Statement::Out(expression)]),
            Err(RuntimeError::Message("division by zero".to_owned()))
        );
    }

    #[test]
    fn source_runtime_apl_vm_propagates_integer_overflow_prelude() {
        let error = run_source_with_prelude(
            r#"
            AVStr source = "AVInt value = input \nout -value"
            VTime output = vm.run_source_with_input(source, ["-9223372036854775808"])
            out output
            "#,
        )
        .unwrap_err();

        let RuntimeError::Message(message) = error else {
            panic!("expected runtime error");
        };
        assert!(message.starts_with("integer overflow in sub"));
        assert!(message.contains("in `vm.eval_unary`"));
    }

    #[test]
    fn source_runtime_uses_pow_builtin() {
        let output = run_source(
            r#"
            AVInt x = pow(2, 3)
            AVFloat y = pow(2.0, 3)
            AVFloat root = pow(81, 1.0 / 2.0)
            AVFloat reciprocal = pow(16.0, -0.5)
            AVFloat non_real = pow(-4.0, 0.5)
            AVInt bad = pow(2, -1)
            ASVInt hidden = 2
            ASVInt hidden_pow = pow(hidden, 2)
            out x
            out y == 8.0
            out root
            out reciprocal
            out non_real
            out bad
            "#,
        )
        .unwrap();

        assert_eq!(output, "8true90.25NONENONE");
    }

    #[test]
    fn source_runtime_uses_power_operator() {
        let output = run_source(
            r#"
            AVInt nested = 2 ** 3 ** 2
            AVInt signed = -2 ** 2
            AVFloat decimal = 2.0 ** 3
            AVFloat root = 81 ** (1.0 / 2.0)
            AVFloat non_real = (-4.0) ** 0.5
            AVInt negative = 2 ** -1
            AVInt overflow = 2 ** 63
            ASVInt hidden = 3
            ASVInt protected = hidden ** 2
            AVStr type_name = ""
            AVStr protection = ""
            type_name, protection = info(protected)
            out nested
            out signed
            out decimal
            out root
            out non_real
            out negative
            out overflow
            out type_name
            out protection
            "#,
        )
        .unwrap();

        assert_eq!(output, "512489NONENONENONEIntASV");
    }

    #[test]
    fn source_runtime_uses_remainder_operator() {
        let output = run_source(
            r#"
            AVInt cycle = 17
            cycle %= 5
            AVFloat decimal = 5.5 % 2.0
            ASVInt hidden = -17
            ASVInt protected = hidden % 5
            AVStr type_name = ""
            AVStr protection = ""
            type_name, protection = info(protected)
            out 2 + 10 % 4 * 3
            out cycle
            out decimal
            out type_name
            out protection
            "#,
        )
        .unwrap();

        assert_eq!(output, "821.5IntASV");
    }

    #[test]
    fn integer_remainder_errors_are_explicit() {
        for (source, expected) in [
            ("out 1 % 0", "remainder by zero"),
            (
                "AVInt value = -9223372036854775808 \nout value % -1",
                "integer overflow in rem",
            ),
        ] {
            assert_eq!(
                run_source(source),
                Err(RuntimeError::Message(expected.to_owned()))
            );
        }
    }

    #[test]
    fn source_runtime_out_appends_and_strings_decode_escapes() {
        let output = run_source(
            r#"
            out "value="
            out 42
            out "\n"
            out "quote: \" slash: \\ tab:\t nul:\0"
            "#,
        )
        .unwrap();

        assert_eq!(output, "value=42\nquote: \" slash: \\ tab:\t nul:\0");
    }

    #[test]
    fn runs_while_with_limit() {
        let output = run(vec![
            Statement::VariableDecl(VariableDecl {
                kind: VariableKind::Av,
                value_type: ValueType::Int,
                name: "x".to_owned(),
                initial_value: Expression::Literal(Value::Int(0)),
            }),
            Statement::While(WhileStatement {
                condition: Expression::Binary {
                    left: Box::new(Expression::Variable("x".to_owned())),
                    operator: BinaryOperator::Less,
                    right: Box::new(Expression::Literal(Value::Int(10))),
                },
                limit: Expression::Literal(Value::Int(3)),
                body: vec![Statement::Assignment(Assignment {
                    name: "x".to_owned(),
                    operator: AssignmentOperator::AddAssign,
                    value: Expression::Literal(Value::Int(1)),
                })],
                limit_body: None,
                else_body: None,
            }),
            Statement::Out(Expression::Variable("x".to_owned())),
        ])
        .unwrap();

        assert_eq!(output, "3");
    }

    #[test]
    fn source_runtime_supports_dynamic_loop_limits_and_postfix_assignment() {
        let output = run_source(
            r#"
            AVInt limit = 2
            AVInt count = 0
            while (true) (limit) {
              count++
              limit = 0
            }
            count--
            out count
            "#,
        )
        .unwrap();

        assert_eq!(output, "1");
    }

    #[test]
    fn match_and_while_handlers_follow_their_completion_causes() {
        let output = run_source(
            r#"
            AVInt count = 0
            match 4 {
              case 1, 2 {
out "small"
}
              case 3..5 {
out "range"
}
              case default {
out "default"
}
            }
            while (false) (3) {
out "bad-body"
} limit {
out "bad-limit"
} else {
out ":else"
}
            while (true) (2) {
count += 1
} limit {
out ":limit"
} else {
out "bad-else"
}
            while (count < 3) (5) {
count += 1
} limit {
out "bad-limit"
} else {
out "bad-else"
}
            while (true) (1) {
break
} limit {
out "bad-break"
} else {
out "bad-break"
}
            out ":"
            out count
            "#,
        )
        .unwrap();

        assert_eq!(output, "range:else:limit:3");
    }

    #[test]
    fn error_return_terminates_the_whole_program_with_its_code() {
        let error = run_source(
            r#"
            func anys VTime abort() {
              return(ERR=["boom"][7])
            }
            abort()
            out "unreachable"
            "#,
        )
        .unwrap_err();

        assert_eq!(
            error,
            RuntimeError::FailedWithCode {
                message: "boom".to_owned(),
                code: 7,
            }
        );
    }

    #[test]
    fn float_to_int_truncates_toward_zero() {
        let output = run_source("out int(3.7) \nout int(-3.7)").unwrap();

        assert_eq!(output, "3-3");
    }

    #[test]
    fn json_conversion_and_typed_input_validate_json() {
        let output = run_source("out json(\"{\") \nout json(\"42\")").unwrap();
        assert_eq!(output, "NONE42");

        let program = apl_parser::parse_program("AVJson value = input \nout value").unwrap();
        validate_program(&program).unwrap();
        let invalid = run_program(&program, vec!["{".to_owned()]).unwrap();
        let valid = run_program(&program, vec!["[1, 2]".to_owned()]).unwrap();
        assert_eq!(invalid.stdout, "NONE");
        assert_eq!(valid.stdout, "[1, 2]");
    }

    #[test]
    fn runs_nested_list_indexing() {
        let output = run(vec![
            Statement::ListDecl(ListDecl {
                name: "matrix".to_owned(),
                elements: vec![ListElement {
                    value: Expression::ListLiteral(vec![
                        ListElement {
                            value: Expression::Literal(Value::Int(1)),
                            protection: None,
                        },
                        ListElement {
                            value: Expression::Literal(Value::Int(2)),
                            protection: None,
                        },
                    ]),
                    protection: None,
                }],
            }),
            Statement::VTimeDecl(apl_core::VTimeDecl {
                name: "cell".to_owned(),
                initial_value: Expression::Index {
                    target: Box::new(Expression::Index {
                        target: Box::new(Expression::Variable("matrix".to_owned())),
                        index: Box::new(Expression::Literal(Value::Int(0))),
                    }),
                    index: Box::new(Expression::Literal(Value::Int(1))),
                },
            }),
            Statement::Out(Expression::Variable("cell".to_owned())),
        ])
        .unwrap();

        assert_eq!(output, "2");
    }

    #[test]
    fn source_runtime_handles_functions_lists_loops_and_slices() {
        let output = run_source(
            r#"
            List nums = [1, 2, 3, 4]
            AVInt total = 0

            func anys VTime inc(anys VTime value) {
              return value + 1
            }

            pick(nums[:3]): item {
              VTime next = inc(item)
              total += next
            }

            out total
            "#,
        )
        .unwrap();

        assert_eq!(output, "9");
    }

    #[test]
    fn source_runtime_handles_negative_step_slices() {
        let output = run_source(
            r#"
            List nums = [1, 2, 3]
            VTime reversed_nums = nums[::-1]
            AVStr text = "APL"
            VTime reversed_text = text[::-1]
            List empty = []
            VTime reversed_empty = empty[::-1]

            out get(reversed_nums, 0)
            out get(reversed_nums, 2)
            out reversed_text
            out len(reversed_empty)
            "#,
        )
        .unwrap();

        assert_eq!(output, "31LPA0");
    }

    #[test]
    fn source_runtime_rejects_zero_slice_step() {
        assert_eq!(
            run_source("List values = [1, 2, 3] \nVTime invalid = values[::0]"),
            Err(RuntimeError::Message("zero slice step".to_owned()))
        );
    }

    #[test]
    fn source_runtime_uses_apl_lexer_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = join(["AVInt x += 42 out ", char(34), "ok", char(34), " # ignored"], "")
            VTime tokens = lexer.tokenize(source)
            VTime first = get(tokens, 0)
            VTime op = get(tokens, 2)
            VTime string = get(tokens, 5)
            out len(tokens)
            out lexer.token_value(first)
            out lexer.token_kind(first)
            out lexer.token_value(op)
            out lexer.token_kind(op)
            out lexer.token_value(string)
            out lexer.token_kind(string)
            "#,
        )
        .unwrap();

        assert_eq!(output, "6AVIntKeyword+=SymbolokStr");
    }

    #[test]
    fn source_runtime_apl_lexer_decodes_and_validates_escapes() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = join([char(34), "line", char(92), "n", " tab", char(92), "t", " nul", char(92), "0", " slash", char(92), char(92), " quote", char(92), char(34), char(34)], "")
            VTime token = get(lexer.tokenize(source), 0)

            AVStr invalid_source = join([char(34), "bad", char(92), "q", char(34)], "")
            VTime invalid = get(lexer.tokenize(invalid_source), 0)

            AVStr unfinished_source = join([char(34), "bad", char(92)], "")
            VTime unfinished = get(lexer.tokenize(unfinished_source), 0)

            out lexer.token_value(token)
            out "|"
            out lexer.token_kind(invalid)
            out ":"
            out lexer.token_value(invalid)
            out "|"
            out lexer.token_kind(unfinished)
            out ":"
            out lexer.token_value(unfinished)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "line\n tab\t nul\0 slash\\ quote\"|Error:invalid escape sequence `\\q`|Error:unterminated escape sequence"
        );
    }

    #[test]
    fn source_runtime_supports_vtime_list_add_and_join() {
        let output = run_source(
            r#"
            VTime chars = []
            add(chars, "A")
            add(chars, "P")
            add(chars, "L")
            out join(chars, "")
            out ord("A")
            out char(65)
            "#,
        )
        .unwrap();

        assert_eq!(output, "APL65A");
    }

    #[test]
    fn source_runtime_uses_apl_parser_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 42 \nout x \nx += 1"
            VTime statements = parser.parse_source(source)
            VTime decl = get(statements, 0)
            VTime out_node = get(statements, 1)
            VTime assign = get(statements, 2)
            VTime literal = get(decl, 3)
            AVStr loop_source = "while (true) (-1) { \nbreak \n}"
            VTime loop_node = get(parser.parse_source(loop_source), 0)

            out len(statements)
            out parser.node_kind(decl)
            out get(decl, 1)
            out get(decl, 2)
            out parser.expr_kind(literal)
            out parser.expr_value(literal)
            out parser.node_kind(out_node)
            out parser.node_kind(assign)
            out get(assign, 2)
            out parser.node_kind(loop_node)
            out get(loop_node, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3DeclAVIntxInt42OutAssign+=While[Int, -1]");
    }

    #[test]
    fn source_runtime_parser_keeps_positions_out_of_the_success_ast() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 1 \nif true { \nout missing \n}"
            VTime compact = parser.parse_source(source)
            VTime located = parser.parse_source_with_positions(source)
            VTime compact_decl = get(compact, 0)
            VTime located_decl = get(located, 0)
            VTime nested_out = get(get(get(located, 1), 2), 0)

            out len(compact_decl)
            out parser.node_token_index(compact_decl) == NONE
            out len(located_decl)
            out parser.node_token_index(located_decl)
            out parser.node_token_index(nested_out)
            "#,
        )
        .unwrap();

        assert_eq!(output, "4true609");
    }

    #[test]
    fn source_runtime_apl_parser_keeps_syntax_like_strings_literal() {
        let output = run_source_with_prelude(
            r#"
            VTime quote = char(34)
            AVStr source = "out \"(\" \nout \"[\" \nout \"]\" \nout \"input\" \nout \"secret\" \nout \"-\""
            VTime statements = parser.parse_source(source)
            out len(statements)

            pick(statements): statement {
              VTime expression = get(statement, 1)
              out parser.expr_kind(expression)
              out parser.expr_value(expression)
            }

            AVStr index_source = "List values = [\"a\"] \nVTime value = values[\":\"] \nout value"
            VTime index_statements = parser.parse_source(index_source)
            VTime index_expression = get(get(index_statements, 1), 2)
            VTime string_index = get(index_expression, 2)
            out parser.expr_kind(index_expression)
            out parser.expr_kind(string_index)
            out parser.expr_value(string_index)
            "#,
        )
        .unwrap();

        assert_eq!(output, "6Str(Str[Str]StrinputStrsecretStr-IndexStr:");
    }

    #[test]
    fn source_runtime_apl_parser_accepts_bare_stop_at_statement_boundaries() {
        let output = run_source_with_prelude(
            r#"
            AVStr block_source = "func anys VTime halt() { \nstop \n} \nout \"before\" \nVTime unused = halt() \nout \"after\""
            AVStr statement_source = "out \"before\" \nstop \nout \"after\""
            VTime block_report = bootstrap.run_report(block_source)
            VTime statement_report = bootstrap.run_report(statement_source)

            out get(block_report, 0)
            out len(get(block_report, 1))
            out get(get(block_report, 1), 0)
            out get(statement_report, 0)
            out len(get(statement_report, 1))
            out get(get(statement_report, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "STOP1beforeSTOP1before");
    }

    #[test]
    fn source_runtime_uses_apl_ir_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 42 \nout x \nx += 1"
            VTime program = ir.compile_source(source)
            VTime decl = get(program, 0)
            VTime out_instruction = get(program, 1)
            VTime assign = get(program, 2)
            VTime literal = get(decl, 3)

            out len(program)
            out ir.opcode(decl)
            out get(decl, 1)
            out get(decl, 2)
            out ir.expr_opcode(literal)
            out ir.expr_value(literal)
            out ir.opcode(out_instruction)
            out ir.opcode(assign)
            out get(assign, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3DECLAVIntxLITERAL42OUTASSIGN+=");
    }

    #[test]
    fn source_runtime_preserves_thread_body_until_native_boundary() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "station depot { \n  links inbox \n} \nstation inbox { \n  write AVInt payload = 7 \n} \nthread worker { \n  AVInt count = 1 \n  start depot \n  go inbox when payload == 7 \n  count += payload \n  out count \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime lowered = native.lower_linked_artifact_report(get(linked, 1))
            out get(linked, 0)
            out get(lowered, 0)
            out get(lowered, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKFAILthread bodies require the host scheduler before native lowering"
        );
    }

    #[test]
    fn source_runtime_vm_executes_thread_body_and_guarded_move() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "station depot { \n  links inbox \n} \nstation inbox { \n  write AVBool ready = true \n  write AVInt payload = 7 \n} \nthread worker { \n  AVInt count = 1 \n  start depot \n  go inbox when ready == true \n  count += payload \n  out count \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime loaded = bootstrap.load_linked_artifact_report(get(linked, 1))
            VTime result = bootstrap.run_loaded_image_report(get(loaded, 1))
            out get(result, 0)
            out get(get(result, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OK8");
    }

    #[test]
    fn source_runtime_vm_resumes_nested_if_after_guarded_move() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "station depot { \n  links inbox \n} \nstation inbox { \n  write AVBool ready = true \n  write AVInt value = 42 \n} \nthread consumer { \n  start depot \n  if true { \n    VTime prefix = \"received: \" \n    go inbox when ready == true \n    out prefix \n    out value \n  } \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime loaded = bootstrap.load_linked_artifact_report(get(linked, 1))
            VTime result = bootstrap.run_loaded_image_report(get(loaded, 1))
            out get(result, 0)
            pick(get(result, 1)): item {
              out item
            }
            "#,
        )
        .unwrap();

        assert_eq!(output, "OKreceived: 42");
    }

    #[test]
    fn source_runtime_vm_resumes_nested_while_after_guarded_move() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "station depot { \n  links inbox \n} \nstation inbox { \n  write AVBool ready = true \n  write AVInt value = 42 \n} \nthread consumer { \n  AVInt count = 0 \n  start depot \n  while (count < 1) (2) { \n    go inbox when ready == true \n    count += 1 \n  } \n  out value \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime loaded = bootstrap.load_linked_artifact_report(get(linked, 1))
            VTime result = bootstrap.run_loaded_image_report(get(loaded, 1))
            out get(result, 0)
            out get(get(result, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OK42");
    }

    #[test]
    fn source_runtime_vm_resumes_nested_match_after_guarded_move() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "station depot { \n  links inbox \n} \nstation inbox { \n  write AVBool ready = true \n  write AVInt value = 42 \n} \nthread consumer { \n  start depot \n  match 2 { \n    case 2 { \n      go inbox when ready == true \n      out value \n    } \n    case default { \n      out 0 \n    } \n  } \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime loaded = bootstrap.load_linked_artifact_report(get(linked, 1))
            VTime result = bootstrap.run_loaded_image_report(get(loaded, 1))
            out get(result, 0)
            out get(get(result, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OK42");
    }

    #[test]
    fn source_runtime_vm_resumes_nested_pick_after_guarded_move() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "station depot { \n  links inbox \n} \nstation inbox { \n  write AVBool ready = true \n  write AVInt value = 42 \n} \nthread consumer { \n  start depot \n  pick ([1, 2]): item { \n    if item == 2 { \n      go inbox when ready == true \n      out value \n    } \n  } \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime loaded = bootstrap.load_linked_artifact_report(get(linked, 1))
            VTime result = bootstrap.run_loaded_image_report(get(loaded, 1))
            out get(result, 0)
            out get(get(result, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OK42");
    }

    #[test]
    fn source_runtime_vm_preserves_loop_control_around_nested_move() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "station depot { \n  links inbox \n} \nstation inbox { \n  write AVBool ready = true \n  write AVInt value = 42 \n} \nthread consumer { \n  AVInt count = 0 \n  start depot \n  while (count < 2) (-1) { \n    if count == 0 { \n      go inbox when ready == true \n    } \n    count += 1 \n    if count == 1 { \n      continue \n    } \n    break \n  } \n  out value \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime loaded = bootstrap.load_linked_artifact_report(get(linked, 1))
            VTime result = bootstrap.run_loaded_image_report(get(loaded, 1))
            out get(result, 0)
            out get(get(result, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OK42");
    }

    #[test]
    fn source_runtime_uses_apl_vm_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 41 \nx += 1 \nout x"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "142");
    }

    #[test]
    fn source_runtime_uses_apl_vm_if_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 1 \nif x == 1 { \nx += 41 \nout x \n} \nif x != 42 { \nout 0 \n}"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "142");
    }

    #[test]
    fn source_runtime_uses_apl_vm_else_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 1 \nif x == 2 { \nout 0 \n} else { \nx += 41 \nout x \n}"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "142");
    }

    #[test]
    fn source_runtime_uses_apl_vm_else_if_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 2 \nif x == 1 { \nout 1 \n} else if x == 2 { \nout 42 \n} else { \nout 0 \n}"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "142");
    }

    #[test]
    fn source_runtime_uses_apl_vm_while_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 0 \nwhile ( x < 3 ) ( 10 ) { \nx += 1 \nout x \n}"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3123");
    }

    #[test]
    fn source_runtime_uses_apl_vm_loop_flow_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 0 \nwhile ( x < 10 ) ( 20 ) { \nx += 1 \nif x == 2 { \ncontinue \n} \nif x == 5 { \nbreak \n} \nout x \n} \nout x"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            "#,
        )
        .unwrap();

        assert_eq!(output, "41345");
    }

    #[test]
    fn source_runtime_uses_apl_vm_function_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime sum_two(anys VTime left, anys VTime right) { \nreturn left + right \n} \nAVInt x = sum_two(20, 22) \nout x"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "142");
    }

    #[test]
    fn source_runtime_apl_vm_scopes_calls_and_blocks() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt counter = 0 \nfunc anys VTime bump(anys VTime value) { \nVTime index = value \nif true { \nVTime local = index \nindex += 1 \n} \ncounter += index \nreturn index \n} \nfunc anys VTime wrap(anys VTime value) { \nVTime index = 40 \nreturn bump(value) + index \n} \nout wrap(1) \nout counter"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "2422");
    }

    #[test]
    fn source_runtime_uses_apl_vm_list_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "List items = [1, 2] \nadd(items, 3) \nVTime first = get(items, 0) \nVTime last = pop(items) \nout first \nout last \nout len(items)"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3132");
    }

    #[test]
    fn source_runtime_uses_apl_vm_index_slice_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "List items = [1, 2, 3, 4] \nVTime first = items[0] \nVTime tail = items[1:] \nAVStr text = \"APL\" \nout first \nout get(tail, 0) \nout get(tail, 2) \nout text[::-1]"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            "#,
        )
        .unwrap();

        assert_eq!(output, "4124LPA");
    }

    #[test]
    fn source_runtime_uses_apl_vm_pick_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "List items = [1, 2, 3, 4] \nAVInt total = 0 \npick(items): item { \nif item == 2 { \ncontinue \n} \nif item == 4 { \nbreak \n} \ntotal += item \n} \nout total \nout item"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "24NONE");
    }

    #[test]
    fn source_runtime_uses_apl_vm_info_and_secret_out_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr typ = \"\" \nAVStr level = \"\" \nSASVStr master = \"root\" \ntyp, level = info(master) \nout typ \nout level \nout master"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3StrSASVDENIED");
    }

    #[test]
    fn source_runtime_uses_apl_vm_derived_secret_out_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "ASVStr token = \"root\" \nVTime tmp = token \nList items = [token] \nout tmp \nout token == token \nout items \nout get(items, 0)"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            "#,
        )
        .unwrap();

        assert_eq!(output, "4DENIEDDENIEDDENIEDDENIED");
    }

    #[test]
    fn source_runtime_rejects_apl_vm_secret_downgrade_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "out \"before\" \nASVStr token = \"root\" \nVTime tmp = token \nAVStr public = tmp \nout public \nout \"after\""
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "1beforeNONE");
    }

    #[test]
    fn source_runtime_rejects_apl_vm_duplicate_names_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr duplicate_var = "AVInt x = 1 \nout x \nAVStr x = \"bad\" \nout x"
            AVStr duplicate_func = "func anys VTime same() { \nreturn 1 \n} \nfunc anys VTime same() { \nreturn 2 \n} \nout same()"
            VTime var_output = vm.run_source(duplicate_var)
            VTime func_output = vm.run_source(duplicate_func)

            out len(var_output)
            out get(var_output, 0)
            out get(var_output, 1)
            out len(func_output)
            out get(func_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "11NONE0NONE");
    }

    #[test]
    fn source_runtime_rejects_apl_vm_unknown_mutation_targets_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr assign_source = "out \"before\" \nmissing = 4 \nout \"after\""
            AVStr secretup_source = "out \"start\" \nsecretup(missing) \nout \"after\""
            VTime assign_output = vm.run_source(assign_source)
            VTime secretup_output = vm.run_source(secretup_source)

            out len(assign_output)
            out get(assign_output, 0)
            out get(assign_output, 1)
            out len(secretup_output)
            out get(secretup_output, 0)
            out get(secretup_output, 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "1beforeNONE1startNONE");
    }

    #[test]
    fn source_runtime_rejects_apl_vm_bad_compound_assignments_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr public_source = "AVInt x = 1 \nx += 2 \nout x"
            AVStr secret_source = "ASVInt x = 1 \nx += 2 \nout x"
            AVStr string_source = "AVStr text = \"a\" \ntext += \"b\" \nout text"
            AVStr list_source = "List items = [1] \nitems = [2] \nout items"
            VTime public_output = vm.run_source(public_source)
            VTime secret_report = vm.run_source_report(secret_source)
            VTime string_report = vm.run_source_report(string_source)
            VTime list_report = vm.run_source_report(list_source)

            out get(public_output, 0)
            out get(secret_report, 0)
            out get(string_report, 0)
            out get(list_report, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3FAILFAILFAIL");
    }

    #[test]
    fn source_runtime_rejects_apl_vm_bad_info_targets_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr ok_source = "AVStr typ = \"\" \nAVStr level = \"\" \nSASVStr master = \"root\" \ntyp, level = info(master) \nout typ \nout level"
            AVStr missing_target_source = "out \"before\" \nSASVStr master = \"root\" \ntyp, level = info(master) \nout typ"
            AVStr secret_target_source = "ASVStr typ = \"\" \nAVStr level = \"\" \nAVStr public = \"x\" \ntyp, level = info(public) \nout level"
            AVStr vtime_source = "AVStr typ = \"\" \nAVStr level = \"\" \nVTime tmp = 1 \ntyp, level = info(tmp) \nout typ"
            VTime ok_output = vm.run_source(ok_source)
            VTime missing_target_report = vm.run_source_report(missing_target_source)
            VTime secret_target_report = vm.run_source_report(secret_target_source)
            VTime vtime_report = vm.run_source_report(vtime_source)

            out get(ok_output, 0)
            out get(ok_output, 1)
            out get(missing_target_report, 0)
            out get(get(missing_target_report, 1), 0)
            out get(secret_target_report, 0)
            out get(vtime_report, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "StrSASVFAILbeforeFAILFAIL");
    }

    #[test]
    fn source_runtime_guards_apl_vm_list_mutation_builtins_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "List items = [1] \nadd(items, 2) \nAVInt x = 7 \nVTime bad_add = add(x, 9) \nVTime missing_add = add(missing, 1) \nVTime missing_pop = pop(missing) \nout len(items) \nout pop(items) \nout len(items) \nout bad_add \nout missing_add \nout missing_pop"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            out get(vm_output, 4)
            out get(vm_output, 5)
            "#,
        )
        .unwrap();

        assert_eq!(output, "6221NONENONENONE");
    }

    #[test]
    fn source_runtime_uses_apl_vm_secret_aware_stop_fail_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr public_stop = "stop \"done\" \nout \"after\""
            AVStr secret_stop = "ASVStr token = \"root\" \nstop token \nout \"after\""
            AVStr public_fail = "fail \"bad\" \nout \"after\""
            VTime stop_output = vm.run_source(public_stop)
            VTime secret_output = vm.run_source(secret_stop)
            VTime fail_output = vm.run_source(public_fail)

            out len(stop_output)
            out get(stop_output, 0)
            out len(secret_output)
            out get(secret_output, 0)
            out len(fail_output)
            out get(fail_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "1done1DENIED1bad");
    }

    #[test]
    fn source_runtime_propagates_apl_vm_stop_fail_through_function_calls_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr stop_source = "func anys VTime halt() { \nstop \"done\" \n} \nout \"before\" \nVTime unused = halt() \nout \"after\""
            AVStr fail_source = "func anys VTime reject() { \nfail \"bad\" \n} \nout \"before\" \nVTime unused = reject() \nout \"after\""
            AVStr nested_source = "func anys VTime halt() { \nstop \"deep\" \n} \nfunc anys VTime late() { \nout \"late\" \nreturn 1 \n} \nfunc anys VTime pair(anys VTime left, anys VTime right) { \nreturn left \n} \nout \"before\" \nVTime unused = pair(halt(), late()) \nout \"after\""
            VTime stop_report = vm.run_source_report(stop_source)
            VTime fail_report = vm.run_source_report(fail_source)
            VTime nested_report = vm.run_source_report(nested_source)

            out get(stop_report, 0)
            out len(get(stop_report, 1))
            out get(get(stop_report, 1), 0)
            out get(get(stop_report, 1), 1)
            out get(fail_report, 0)
            out len(get(fail_report, 1))
            out get(get(fail_report, 1), 0)
            out get(get(fail_report, 1), 1)
            out get(nested_report, 0)
            out len(get(nested_report, 1))
            out get(get(nested_report, 1), 0)
            out get(get(nested_report, 1), 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "STOP2beforedoneFAIL2beforebadSTOP2beforedeep");
    }

    #[test]
    fn source_runtime_uses_apl_vm_grouped_logical_conditions_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVBool a = true \nAVBool b = false \nASVBool hidden = true \nif (a == true) and (b != true) { \nout \"ok\" \n} \nif (hidden == true) or (b == true) { \nout hidden == true \n}"
            VTime vm_report = vm.run_source_report(source)
            VTime vm_output = get(vm_report, 1)

            out get(vm_report, 0)
            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "FAIL2oksecret-dependent control flow denied");
    }

    #[test]
    fn source_runtime_uses_apl_vm_expression_precedence_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 1 + 2 * 3 \nAVInt y = (1 + 2) * 3 \nAVBool ok = (x == 7) and (y == 9) or false \nout x \nout y \nout ok"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "379true");
    }

    #[test]
    fn source_runtime_uses_apl_vm_float_literals_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVFloat x = 1.5 \nAVFloat y = -2.5 \nAVFloat z = x + y \nout z \nout z < 0.0"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "2-1true");
    }

    #[test]
    fn source_runtime_uses_apl_vm_unary_expressions_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 4 \nAVInt y = -x \nAVFloat z = -1.5 \nAVBool flag = false \nout y \nout z \nout not flag \nout -(x + 1)"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            "#,
        )
        .unwrap();

        assert_eq!(output, "4-4-1.5true-5");
    }

    #[test]
    fn source_runtime_uses_apl_vm_pow_builtin_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = pow(2, 3) \nAVFloat y = pow(2.0, 3) \nAVInt bad = pow(2, -1) \nASVInt hidden = 2 \nout x \nout y == 8.0 \nout bad \nout pow(hidden, 2)"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            "#,
        )
        .unwrap();

        assert_eq!(output, "48trueNONEDENIED");
    }

    #[test]
    fn source_runtime_uses_apl_vm_power_operator_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt nested = 2 ** 3 ** 2 \nAVInt signed = -2 ** 2 \nAVFloat decimal = 2.0 ** 3 \nAVInt negative = 2 ** -1 \nAVInt overflow = 2 ** 63 \nout nested \nout signed \nout decimal \nout negative \nout overflow"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            pick(vm_output): item {
              out item
            }
            "#,
        )
        .unwrap();

        assert_eq!(output, "551248NONENONE");
    }

    #[test]
    fn source_runtime_uses_apl_vm_remainder_operator_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt cycle = 17 \ncycle %= 5 \nAVFloat decimal = 5.5 % 2.0 \nout 2 + 10 % 4 * 3 \nout cycle \nout -17 % 5 \nout decimal"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            pick(vm_output): item {
              out item
            }
            "#,
        )
        .unwrap();

        assert_eq!(output, "482-21.5");
    }

    #[test]
    fn source_runtime_apl_vm_propagates_remainder_errors_prelude() {
        for (driver, expected) in [
            (
                r#"AVStr source = "out 1 % 0"
VTime output = vm.run_source(source)
out output"#,
                "remainder by zero",
            ),
            (
                r#"AVStr source = "AVInt value = -9223372036854775808 \nout value % -1"
VTime output = vm.run_source(source)
out output"#,
                "integer overflow in rem",
            ),
        ] {
            let error = run_source_with_prelude(driver).unwrap_err();
            let RuntimeError::Message(message) = error else {
                panic!("expected runtime error");
            };
            assert!(message.starts_with(expected), "unexpected error: {message}");
            assert!(message.contains("in `vm.eval_binary`"));
        }
    }

    #[test]
    fn source_runtime_apl_checker_validates_power_operator_prelude() {
        assert_eq!(
            apl_compile_outcomes(&[
                "AVInt value = 2 ** 8",
                "AVFloat value = 2.0 ** 8",
                "AVFloat value = 2 ** 2.0",
                "AVInt hidden = 2 \nASVInt result = hidden ** 8",
                "AVInt value = true ** 2",
                "ASVInt hidden = 2 \nAVInt leaked = hidden ** 8",
            ]),
            vec!["OK", "OK", "OK", "OK", "FAIL", "FAIL"]
        );
    }

    #[test]
    fn source_runtime_uses_apl_vm_self_check_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 4 \nout x =self= \nx += 1 \nout x =self= \nASVStr token = \"root\" \nout token =self="
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3truefalseDENIED");
    }

    #[test]
    fn source_runtime_executes_standalone_function_calls() {
        let output = run_source(
            r#"
            AVInt total = 0
            func anys VTime add_to_total(anys VTime value) {
              total += value
              return total
            }
            add_to_total(40)
            add_to_total(2)
            out total
            "#,
        )
        .unwrap();

        assert_eq!(output, "42");
    }

    #[test]
    fn source_runtime_uses_apl_vm_conversion_builtins_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr raw = \"42\" \nAVStr bad = \"no\" \nASVStr hidden = \"7\" \nout int(raw) \nout int(bad) \nout bool(\"true\") \nout str(42) \nout int(hidden)"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            out get(vm_output, 4)
            out get(vm_output, 1) == "NONE"
            "#,
        )
        .unwrap();

        assert_eq!(output, "542NONEtrue42DENIEDtrue");
    }

    #[test]
    fn source_runtime_uses_apl_vm_secretup_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr token = \"root\" \nAVStr typ = \"\" \nAVStr level = \"\" \nsecretup(token) \ntyp, level = info(token) \nout level \nout token \nsecretup(token) \ntyp, level = info(token) \nout level \nout token =self="
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            "#,
        )
        .unwrap();

        assert_eq!(output, "4ASVDENIEDSASVDENIED");
    }

    #[test]
    fn source_runtime_uses_apl_vm_string_helper_builtins_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr text = \"A P L\" \nList parts = split(text, \" \") \nASVStr hidden = \"secret words\" \nout len(parts) \nout join(parts, \"-\") \nout contains(text, \"P\") \nout ord(\"A\") \nout char(90) \nout split(hidden, \" \")"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            out get(vm_output, 4)
            out get(vm_output, 5)
            "#,
        )
        .unwrap();

        assert_eq!(output, "63A-P-Ltrue65ZDENIED");
    }

    #[test]
    fn source_runtime_uses_apl_vm_tagged_list_elements_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr typ = \"\" \nAVStr level = \"\" \nList items = [1:SASV, \"public\"] \nadd(items, \"hidden\":ASV) \nset(items, 1, \"replaced\":ASV) \ntyp, level = info(items) \nout typ \nout level \nout items \nout get(items, 0) \nout get(items, 1) \nout get(items, 2) \npick(items): item { \nout item \n}"
            VTime vm_report = vm.run_source_report(source)
            VTime vm_output = get(vm_report, 1)

            out get(vm_report, 0)
            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            out get(vm_output, 4)
            out get(vm_output, 5)
            out get(vm_output, 6)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "FAIL7ListSASVDENIEDDENIEDDENIEDDENIEDsecret-dependent control flow denied"
        );
    }

    #[test]
    fn source_runtime_uses_apl_vm_input_placeholders_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr public = input \nASVStr hidden = secret input \nAVStr typ = \"\" \nAVStr level = \"\" \ntyp, level = info(public) \nout typ \nout level \nout public \ntyp, level = info(hidden) \nout typ \nout level \nout hidden"
            VTime vm_output = vm.run_source(source)

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            out get(vm_output, 4)
            out get(vm_output, 5)
            "#,
        )
        .unwrap();

        assert_eq!(output, "6StrAVNONEStrASVDENIED");
    }

    #[test]
    fn source_runtime_uses_apl_vm_input_stream_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr public = input \nASVStr hidden = secret input \nAVStr missing = input \nout public \nout hidden \nout missing"
            VTime vm_output = vm.run_source_with_input(source, ["hello", "token"])

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            "#,
        )
        .unwrap();

        assert_eq!(output, "3helloDENIEDNONE");
    }

    #[test]
    fn source_runtime_runs_compiled_bootstrap_scenario_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVStr public = input \nASVStr hidden = secret input \nAVInt age = input \nList values = [age, 2, [3, 4]] \nfunc anys VTime inc(anys VTime x) { \nreturn x + 1 \n} \nVTime next = inc(age) \nVTime first = values[0] \nout public \nout next \nout first \nAVStr missing = input \nout missing"
            VTime vm_output = bootstrap.run_with_input(source, ["hello", "token", "41"])

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            "#,
        )
        .unwrap();

        assert_eq!(output, "4hello4241NONE");
    }

    #[test]
    fn source_runtime_uses_apl_bootstrap_facade_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = input \nx += 1 \nout x"
            VTime tokens = bootstrap.tokens(source)
            VTime ast = bootstrap.ast(source)
            VTime program = bootstrap.ir(source)
            VTime vm_output = bootstrap.run_with_input(source, ["4"])

            out len(tokens)
            out parser.node_kind(get(ast, 0))
            out ir.opcode(get(program, 0))
            out get(vm_output, 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "11DeclDECL5");
    }

    #[test]
    fn source_runtime_uses_apl_bootstrap_report_facade_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr ok_source = "AVInt x = input \nx += 1 \nout x"
            AVStr stop_source = "out \"before\" \nstop \"done\" \nout \"after\""
            AVStr fail_source = "out \"before\" \nfail \"bad\" \nout \"after\""

            VTime ok_report = bootstrap.run_with_input_report(ok_source, ["4"])
            VTime stop_report = bootstrap.run_report(stop_source)
            VTime fail_report = bootstrap.run_report(fail_source)

            out get(ok_report, 0)
            out get(get(ok_report, 1), 0)
            out get(stop_report, 0)
            out get(get(stop_report, 1), 0)
            out get(get(stop_report, 1), 1)
            out get(fail_report, 0)
            out get(get(fail_report, 1), 0)
            out get(get(fail_report, 1), 1)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OK5STOPbeforedoneFAILbeforebad");
    }

    #[test]
    fn source_runtime_uses_apl_bootstrap_compile_report_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr ok_source = "AVInt x = 1 \nout x"
            AVStr bad_source = "AVInt x 1 out x"

            VTime ok_report = bootstrap.compile_report(ok_source)
            VTime bad_report = bootstrap.compile_report(bad_source)
            VTime bad_run = bootstrap.run_report(bad_source)

            out get(ok_report, 0)
            out ir.opcode(get(get(ok_report, 1), 0))
            out get(bad_report, 0)
            out get(bad_report, 1)
            out get(bad_run, 0)
            out get(get(bad_run, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKDECLFAILparse error at 1:9: declaration expects =FAILparse error at 1:9: declaration expects ="
        );
    }

    #[test]
    fn source_runtime_apl_frontend_reports_unicode_source_positions() {
        let output = run_source_with_prelude(
            r#"
            VTime quote = char(34)
            VTime slash = char(92)
            VTime unicode_source = "out \"ёж\" \nAVInt x 1"
            VTime crlf_source = join(["out 1", char(13), char(10), "AVInt x 1"], "")
            VTime escape_source = join(["out ", quote, char(1105), char(1078), slash, "q", quote], "")
            VTime tokenized = lexer.tokenize_with_offsets(unicode_source)
            VTime offsets = get(tokenized, 1)
            VTime declaration_position = lexer.position_at(unicode_source, get(offsets, 3))
            VTime bad_value_position = lexer.position_at(unicode_source, get(offsets, 5))
            VTime unicode_report = bootstrap.compile_report(unicode_source)
            VTime crlf_report = bootstrap.compile_report(crlf_source)
            VTime escape_report = bootstrap.compile_report(escape_source)

            out get(declaration_position, 0)
            out ":"
            out get(declaration_position, 1)
            out "|"
            out get(bad_value_position, 0)
            out ":"
            out get(bad_value_position, 1)
            out "|"
            out get(unicode_report, 0)
            out get(unicode_report, 1)
            out "|"
            out get(crlf_report, 0)
            out get(crlf_report, 1)
            out "|"
            out get(escape_report, 0)
            out get(escape_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "2:1|2:9|FAILparse error at 2:9: declaration expects =|FAILparse error at 2:9: declaration expects =|FAILparse error at 1:8: invalid escape sequence `\\q`"
        );
    }

    #[test]
    fn source_runtime_checker_reports_nested_statement_position() {
        let output = run_source_with_prelude(
            r#"
            VTime quote = char(34)
            VTime source = join(["out ", quote, char(1105), char(1078), quote, char(10), "if true {", char(10), "  out missing", char(10), "}"], "")
            VTime report = bootstrap.compile_report(source)

            out get(report, 0)
            out get(report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "FAILsemantic error at 3:3: unknown variable `missing`"
        );
    }

    #[test]
    fn source_runtime_apl_frontend_checks_numeric_literal_boundaries() {
        let output = run_source_with_prelude(
            r#"
            AVStr min_source = "AVInt value = -9223372036854775808 \nout value"
            AVStr positive_overflow = "AVInt value = 9223372036854775808"
            AVStr negative_overflow = "AVInt value = -9223372036854775809"
            AVStr trailing_dot = "AVFloat value = 1."

            VTime min_report = bootstrap.run_report(min_source)
            VTime positive_report = bootstrap.compile_report(positive_overflow)
            VTime negative_report = bootstrap.compile_report(negative_overflow)
            VTime float_report = bootstrap.compile_report(trailing_dot)

            out get(min_report, 0)
            out get(get(min_report, 1), 0)
            out get(positive_report, 0)
            out get(positive_report, 1)
            out get(negative_report, 0)
            out get(negative_report, 1)
            out get(float_report, 0)
            out get(float_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OK-9223372036854775808FAILsemantic error at 1:1: integer literal out of rangeFAILsemantic error at 1:1: integer literal out of rangeFAILsemantic error at 1:1: invalid float literal"
        );
    }

    #[test]
    fn source_runtime_apl_frontend_rejects_unclosed_delimiters_and_bad_separators() {
        let output = run_source_with_prelude(
            r#"
            VTime quote = char(34)
            List sources = [
              "if true {\nout 1\n",
              "AVInt value = (1 + 2",
              "VTime value = len([1]",
              "List values = [1, 2",
              "VTime value = pow(2 3)",
              "List values = [1 2]",
              "VTime value = pow(2,)",
              "List values = [1] \nVTime value = values[0",
              "out 1 \n} out 2",
              "if true {\nout 1\n\"}\"\n"
            ]

            pick(sources): source {
              VTime report = bootstrap.compile_report(source)
              out get(report, 0)
              out get(report, 1)
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "FAILparse error at 3:1: expected }FAILparse error at 1:21: group expects )FAILparse error at 1:22: call expects )FAILparse error at 1:20: list expects ]FAILparse error at 1:21: call expects , or )FAILparse error at 1:18: list expects , or ]FAILparse error at 1:21: expected expression after ,FAILparse error at 2:23: index expects ]FAILparse error at 2:1: unexpected }FAILparse error at 3:1: unknown statement"
        );
    }

    #[test]
    fn source_runtime_apl_frontend_enforces_token_roles_and_string_termination() {
        let output = run_source_with_prelude(
            r#"
            VTime quote = char(34)
            List sources = [
              join(["out ", quote, "hello"], ""),
              join(["AVInt ", quote, "x", quote, " = 1"], ""),
              join(["List ", quote, "items", quote, " = []"], ""),
              join(["VTime ", quote, "temp", quote, " = 1"], ""),
              join(["func anys VTime ", quote, "f", quote, "() { return 1 }"], ""),
              join(["func anys VTime f(anys VTime ", quote, "x", quote, ") { return 1 }"], ""),
              "func anys VTime f(anys VTime a b) { return a }",
              "func anys VTime f(anys VTime a, anys VTime ) { return a }",
              join(["pick([1]): ", quote, "item", quote, " { out 1 }"], ""),
              join(["secretup(", quote, "value", quote, ")"], ""),
              join(["type, ", quote, "level", quote, " = info(source)"], ""),
              join(["type, level = info(", quote, "source", quote, ")"], ""),
              join([quote, "if", quote, " true { out 1 }"], ""),
              "VTime value = 1 \n\"+\" 2",
              "VTime value = 1 \n\"==\" 1",
              "VTime value = true \n\"and\" false",
              "AVInt x = 1 \nVTime value = x \n\"=self=\"",
              join(["List values = [1 ", quote, ":", quote, " ASV]"], ""),
              join(["VTime value = secret ", quote, "input", quote], "")
            ]

            pick(sources): source {
              VTime report = bootstrap.compile_report(source)
              out get(report, 0)
              out get(report, 1)
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "FAILparse error at 1:5: unterminated string literalFAILparse error at 1:7: declaration expects identifierFAILparse error at 1:6: list declaration expects identifierFAILparse error at 1:7: vtime declaration expects identifierFAILparse error at 1:17: func expects identifier after contractFAILparse error at 1:30: func expects parameter identifier after contractFAILparse error at 1:32: func expects , or )FAILparse error at 1:44: func expects parameter identifier after contractFAILparse error at 1:12: pick expects item identifierFAILparse error at 1:10: secretup expects identifierFAILparse error at 1:7: info assignment expects identifierFAILparse error at 1:20: info assignment expects source identifierFAILparse error at 1:1: unknown statementFAILparse error at 2:1: unknown statementFAILparse error at 2:1: unknown statementFAILparse error at 2:1: unknown statementFAILparse error at 3:1: unknown statementFAILparse error at 1:18: list expects , or ]FAILsemantic error at 1:1: unknown variable `secret`"
        );
    }

    #[test]
    fn source_runtime_uses_apl_bootstrap_artifact_report_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr ok_source = "AVInt x = 1 \nout x"
            AVStr bad_source = "AVInt x 1 out x"

            VTime ok_report = bootstrap.artifact_report(ok_source)
            VTime bad_report = bootstrap.artifact_report(bad_source)
            VTime artifact = get(ok_report, 1)

            out get(ok_report, 0)
            out artifact[:7]
            out contains(artifact, "DECL")
            out contains(artifact, "OUT")
            out get(bad_report, 0)
            out get(bad_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKAPLIR1:truetrueFAILparse error at 1:9: declaration expects ="
        );
    }

    #[test]
    fn source_runtime_runs_apl_bootstrap_artifact_images_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime inc(anys VTime x) { \nreturn x + 1 \n} \nAVInt x = input \nout inc(x)"
            VTime image_report = bootstrap.artifact_image_report(source)
            VTime image = get(image_report, 1)
            VTime first_run = bootstrap.run_artifact_image_with_input_report(image, ["4"])
            VTime second_run = bootstrap.run_artifact_image_with_input_report(image, ["9"])
            VTime invalid_run = bootstrap.run_artifact_image_report(["BAD"])

            out get(image_report, 0)
            out get(image, 0)
            out ir.opcode(get(get(image, 1), 0))
            out get(first_run, 0)
            out get(get(first_run, 1), 0)
            out get(second_run, 0)
            out get(get(second_run, 1), 0)
            out get(invalid_run, 0)
            out get(get(invalid_run, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OKAPLIR1FUNCOK5OK10FAILinvalid artifact image");
    }

    #[test]
    fn source_runtime_runs_loaded_apl_images_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime inc(anys VTime x) { \nreturn add_one(x) \n} \nfunc anys VTime add_one(anys VTime x) { \nreturn x + 1 \n} \nAVInt x = input \nout inc(x)"
            VTime loaded_report = bootstrap.loaded_image_report(source)
            VTime loaded = get(loaded_report, 1)
            VTime entry_call = get(get(get(loaded, 1), 1), 1)
            VTime inc_call = get(get(get(get(loaded, 2), 2), 0), 0)[1]
            VTime first_run = bootstrap.run_loaded_image_with_input_report(loaded, ["4"])
            VTime second_run = bootstrap.run_loaded_image_with_input_report(loaded, ["9"])
            VTime direct_run = bootstrap.run_with_input_report(source, ["14"])
            VTime invalid_load = bootstrap.load_artifact_image_report(["BAD"])
            VTime invalid_run = bootstrap.run_loaded_image_report(["BAD"])

            out get(loaded_report, 0)
            out get(loaded, 0)
            out ir.opcode(get(get(loaded, 1), 0))
            out len(get(loaded, 1))
            out ir.expr_opcode(entry_call)
            out get(entry_call, 1)
            out ir.expr_opcode(inc_call)
            out get(inc_call, 1)
            out get(first_run, 0)
            out get(get(first_run, 1), 0)
            out get(second_run, 0)
            out get(get(second_run, 1), 0)
            out get(direct_run, 0)
            out get(get(direct_run, 1), 0)
            out get(invalid_load, 0)
            out get(get(invalid_load, 1), 0)
            out get(invalid_run, 0)
            out get(get(invalid_run, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKAPLLOAD2DECL2CALL_SLOT0CALL_SLOT1OK5OK10OK15FAILinvalid artifact imageFAILinvalid loaded image"
        );
    }

    #[test]
    fn source_runtime_apl_linker_retains_only_reachable_functions_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime dead(anys VTime x) { \nreturn x + 100 \n} \nfunc anys VTime even(anys VTime x) { \nif x == 0 { \nreturn true \n} \nreturn odd(x - 1) \n} \nfunc anys VTime unused_middle() { \nreturn dead(1) \n} \nfunc anys VTime odd(anys VTime x) { \nif x == 0 { \nreturn false \n} \nreturn even(x - 1) \n} \nfunc anys VTime recurse(anys VTime x) { \nif x == 0 { \nreturn 0 \n} \nreturn recurse(x - 1) \n} \nout even(4) \nout recurse(3)"
            VTime encoded_report = bootstrap.linked_artifact_report(source)
            VTime encoded = get(encoded_report, 1)
            VTime loaded_report = bootstrap.load_linked_artifact_report(encoded)
            VTime loaded = get(loaded_report, 1)
            VTime entry = vm.loaded_program(loaded)
            VTime functions = vm.loaded_functions(loaded)
            VTime first_call = get(get(entry, 0), 1)
            VTime second_call = get(get(entry, 1), 1)
            VTime run_report = bootstrap.run_loaded_image_report(loaded)

            out get(encoded_report, 0)
            out get(loaded_report, 0)
            out join(vm.func_names(functions), ",")
            out len(vm.func_names(functions))
            out get(first_call, 1)
            out get(second_call, 1)
            out contains(encoded, "dead")
            out contains(encoded, "unused_middle")
            out get(run_report, 0)
            out join(get(run_report, 1), "")
            "#,
        )
        .unwrap();

        assert_eq!(output, "OKOKeven,odd,recurse302falsefalseOKtrue0");
    }

    #[test]
    fn source_runtime_lowers_linked_programs_to_linear_native_ir_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime twice(anys VTime value) { \nreturn value * 2 \n} \nAVInt x = 1 \nout twice(x + 2)"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime lowered = native.lower_linked_artifact_report(get(linked, 1))
            VTime encoded = get(lowered, 1)
            VTime decoded = native.decode_image_report(encoded)
            VTime image = get(decoded, 1)
            VTime entry = get(image, 1)
            VTime functions = get(image, 2)
            VTime function = get(functions, 0)
            VTime body = get(function, 3)

            out get(linked, 0)
            out get(lowered, 0)
            out encoded[:len(native.HEADER)]
            out get(decoded, 0)
            out native.image_is_valid(image)
            out len(entry)

            pick(entry): instruction {
              out native.opcode(instruction)
            }

            out len(functions)
            out get(function, 0)
            out get(function, 1)
            out join(get(function, 2), ",")
            out len(body)

            pick(body): instruction {
              out native.opcode(instruction)
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKAPLLOW1:OKtrue7CONSTDECLARELOADCONSTBINARYCALL_SLOTOUT10twicevalue6LOADCONSTBINARYRETURNNONERETURN"
        );
    }

    #[test]
    fn source_runtime_native_ir_flattens_control_flow_and_scope_unwinds_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt x = 0 \nif true { \nx = 1 \n} else { \nx = 2 \n} \nwhile (x < 3) (4) { \nif x == 1 { \nx += 1 \ncontinue \n} \nif x == 2 { \nbreak \n} \n} \npick([1, 2]): item { \nif item == 1 { \ncontinue \n} \nbreak \n}"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime lowered = native.lower_linked_artifact_report(get(linked, 1))
            VTime image = get(native.decode_image_report(get(lowered, 1)), 1)
            VTime code = get(image, 1)
            VTime labels = 0
            VTime conditional_jumps = 0
            VTime loop_enters = 0
            VTime pick_enters = 0
            List unwinds = []

            pick(code): instruction {
              VTime opcode = native.opcode(instruction)

              if opcode == native.OP_LABEL {
                labels += 1
              }

              if opcode == native.OP_JUMP_IF_FALSE {
                conditional_jumps += 1
              }

              if opcode == native.OP_LOOP_ENTER {
                loop_enters += 1
              }

              if opcode == native.OP_PICK_ENTER {
                pick_enters += 1
              }

              if opcode == native.OP_UNWIND_JUMP {
                add(unwinds, str(get(instruction, 1)))
              }
            }

            out get(linked, 0)
            out get(lowered, 0)
            out native.image_is_valid(image)
            out labels
            out conditional_jumps
            out loop_enters
            out pick_enters
            out join(unwinds, ",")
            "#,
        )
        .unwrap();

        assert_eq!(output, "OKOKtrue166112,2,2,1");
    }

    #[test]
    fn source_runtime_native_ir_covers_current_value_and_statement_surface_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime echo(anys VTime value) { \nreturn value \n} \nAVInt x = input \nAVFloat ratio = 2.5 \nASVStr hidden = secret input \nAVBool same = x =self= \nAVStr type_name = \"\" \nAVStr protection = \"\" \ntype_name, protection = info(x) \nList items = [1:ASV, 2] \nVTime first = items[0] \nVTime part = items[:] \nVTime neg = -x \nx += 1 \nadd(items, 3) \nset(items, 0, 4) \nVTime last = pop(items) \nVTime returned = echo(neg + 2) \nsecretup(x) \nif false { \nfail \"never\" \n} \nout \"ok\" \nstop"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime lowered = native.lower_linked_artifact_report(get(linked, 1))
            VTime image = get(native.decode_image_report(get(lowered, 1)), 1)
            List opcodes = []
            List mutation_targets = []

            pick(get(image, 1)): instruction {
              add(opcodes, native.opcode(instruction))

              if native.opcode(instruction) == native.OP_CALL_BUILTIN {
                VTime name = get(instruction, 1)

                if (name == "add") or (name == "pop") {
                  add(mutation_targets, get(get(instruction, 3), 0))
                }

                if name == "set" {
                  add(mutation_targets, get(get(instruction, 3), 0))
                }
              }
            }

            pick(get(image, 2)): function {
              pick(get(function, 3)): instruction {
                add(opcodes, native.opcode(instruction))
              }
            }

            List expected = [
              native.OP_CONST,
              native.OP_NONE,
              native.OP_INPUT,
              native.OP_SECRET_INPUT,
              native.OP_LOAD,
              native.OP_UNARY,
              native.OP_BINARY,
              native.OP_CALL_BUILTIN,
              native.OP_CALL_SLOT,
              native.OP_LIST,
              native.OP_INDEX,
              native.OP_SLICE,
              native.OP_SELF,
              native.OP_TAG,
              native.OP_DECLARE,
              native.OP_DECLARE_LIST,
              native.OP_DECLARE_VTIME,
              native.OP_ASSIGN,
              native.OP_INFO_ASSIGN,
              native.OP_DROP,
              native.OP_SECRETUP,
              native.OP_OUT,
              native.OP_STOP,
              native.OP_FAIL,
              native.OP_RETURN
            ]
            List missing = []

            pick(expected): opcode {
              if checker.value_exists(opcodes, opcode) != true {
                add(missing, opcode)
              }
            }

            out get(linked, 0)
            out get(lowered, 0)
            out native.image_is_valid(image)
            out len(missing)
            out join(missing, ",")
            out join(mutation_targets, ",")
            "#,
        )
        .unwrap();

        assert_eq!(output, "OKOKtrue0items,items,items");
    }

    #[test]
    fn source_runtime_native_ir_codec_rejects_malformed_images_prelude() {
        let output = run_source_with_prelude(
            r#"
            VTime manifest = [linker.MANIFEST_MAGIC, [["base", []]]]
            VTime bad_label = [native.IMAGE_MAGIC, [[native.OP_JUMP, 7]], [], manifest]
            VTime bad_slot = [native.IMAGE_MAGIC, [[native.OP_CALL_SLOT, 0, 0]], [], manifest]
            VTime duplicate_label = [native.IMAGE_MAGIC, [[native.OP_LABEL, 1], [native.OP_LABEL, 1]], [], manifest]
            VTime stack_underflow = [native.IMAGE_MAGIC, [[native.OP_OUT]], [], manifest]
            VTime stack_residue = [native.IMAGE_MAGIC, [[native.OP_CONST, parser.EXPR_INT, 1]], [], manifest]
            VTime bad_arity_function = [0, "f", ["value"], [[native.OP_NONE], [native.OP_RETURN, 0]]]
            VTime bad_arity = [native.IMAGE_MAGIC, [[native.OP_CALL_SLOT, 0, 0], [native.OP_DROP]], [bad_arity_function], manifest]
            VTime missing_mutation_target = [native.IMAGE_MAGIC, [[native.OP_CONST, parser.EXPR_INT, 1], [native.OP_CONST, parser.EXPR_INT, 2], [native.OP_CALL_BUILTIN, "add", 2, [NONE, NONE]], [native.OP_DROP]], [], manifest]
            VTime bad_label_text = join([native.HEADER, artifact.encode_node(artifact.wrap_value(bad_label))], "")
            VTime bad_slot_text = join([native.HEADER, artifact.encode_node(artifact.wrap_value(bad_slot))], "")
            VTime duplicate_text = join([native.HEADER, artifact.encode_node(artifact.wrap_value(duplicate_label))], "")
            VTime underflow_text = join([native.HEADER, artifact.encode_node(artifact.wrap_value(stack_underflow))], "")
            VTime residue_text = join([native.HEADER, artifact.encode_node(artifact.wrap_value(stack_residue))], "")
            VTime scalar_text = join([native.HEADER, artifact.encode_node(artifact.node_int(1))], "")
            VTime bad_arity_text = join([native.HEADER, artifact.encode_node(artifact.wrap_value(bad_arity))], "")
            VTime mutation_text = join([native.HEADER, artifact.encode_node(artifact.wrap_value(missing_mutation_target))], "")
            VTime valid = native.lower_linked_artifact_report(get(bootstrap.linked_artifact_report("out 1"), 1))
            VTime encoded = get(valid, 1)
            VTime bad_header = native.decode_image_report("BAD")
            VTime trailing = native.decode_image_report(join([encoded, "x"], ""))
            VTime label_report = native.decode_image_report(bad_label_text)
            VTime slot_report = native.decode_image_report(bad_slot_text)
            VTime duplicate_report = native.decode_image_report(duplicate_text)
            VTime underflow_report = native.decode_image_report(underflow_text)
            VTime residue_report = native.decode_image_report(residue_text)
            VTime scalar_report = native.decode_image_report(scalar_text)
            VTime arity_report = native.decode_image_report(bad_arity_text)
            VTime mutation_report = native.decode_image_report(mutation_text)
            VTime encode_report = native.encode_image_report(bad_label)

            out get(valid, 0)
            out get(bad_header, 0)
            out get(bad_header, 1)
            out get(trailing, 0)
            out get(trailing, 1)
            out get(label_report, 0)
            out get(label_report, 1)
            out get(slot_report, 0)
            out get(slot_report, 1)
            out get(duplicate_report, 0)
            out get(duplicate_report, 1)
            out get(underflow_report, 0)
            out get(underflow_report, 1)
            out get(residue_report, 0)
            out get(residue_report, 1)
            out get(scalar_report, 0)
            out get(scalar_report, 1)
            out get(arity_report, 0)
            out get(arity_report, 1)
            out get(mutation_report, 0)
            out get(mutation_report, 1)
            out get(encode_report, 0)
            out get(encode_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKFAILinvalid low IR headerFAILtrailing low IR dataFAILinvalid low IR imageFAILinvalid low IR imageFAILinvalid low IR imageFAILinvalid low IR imageFAILinvalid low IR imageFAILinvalid low IR imageFAILinvalid low IR imageFAILinvalid low IR imageFAILinvalid low IR image"
        );
    }

    #[test]
    fn source_runtime_lowers_native_ir_to_stable_platform_abi_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime twice(anys VTime value) { \nreturn value * 2 \n} \nAVInt x = 1 \nout twice(x + 2)"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime low = native.lower_linked_artifact_report(get(linked, 1))
            VTime lowered = abi.lower_encoded_report(get(low, 1), abi.TARGET_WINDOWS_X64)
            VTime decoded = abi.decode_image_report(get(lowered, 1))
            VTime image = get(decoded, 1)
            VTime target = get(image, 1)
            VTime pool = get(image, 2)
            VTime entry = get(image, 3)
            VTime functions = get(image, 4)
            VTime function = get(functions, 0)

            out get(linked, 0)
            out get(low, 0)
            out get(lowered, 0)
            out get(lowered, 1)[:len(abi.HEADER)]
            out get(decoded, 0)
            out abi.image_is_valid(image)
            out get(target, 1)
            out get(target, 3)
            out get(target, 4)
            out get(target, 6)
            out get(target, 7)
            out len(pool)
            out get(get(pool, 0), 0)
            out get(get(pool, 0), 1)
            out len(entry)
            out get(get(entry, 0), 0)
            out get(get(entry, len(entry) - 1), 0)
            out len(functions)
            out abi.pool_value(pool, get(function, 1))
            out len(get(function, 2))
            out get(get(function, 3), 0)[0]
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKOKAPLABI1:OKtruex86_64-pc-windows-msvccoffwin64163251170211twice14"
        );
    }

    #[test]
    fn source_runtime_native_abi_covers_complete_low_ir_surface_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime echo(anys VTime value) { \nreturn value \n} \nfunc anys VTime abort() { \nreturn(ERR=[\"never\"][7]) \n} \nAVInt x = input \nAVInt named = input sample \nAVFloat ratio = 2.5 \nASVStr hidden = secret input \nAVBool same = x =self= \nAVStr type_name = \"\" \nAVStr protection = \"\" \ntype_name, protection = info(x) \nList items = [1:ASV, 2] \nVTime first = items[0] \nVTime part = items[:] \nVTime neg = -x \nx += 1 \nadd(items, 3) \nset(items, 0, 4) \nVTime last = pop(items) \nVTime returned = echo(neg + 2) \necho(x) \nif false { \nfail \"never\" \nabort() \n} \nwhile (x < 3) (4) { \nx += 1 \nif x == 2 { \ncontinue \n} \nbreak \n} \npick([1, 2]): item { \nif item == 1 { \ncontinue \n} \nbreak \n} \nsecretup(x) \nout \"ok\" \nstop"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime low = native.lower_linked_artifact_report(get(linked, 1))
            VTime lowered = abi.lower_encoded_report(get(low, 1), abi.TARGET_LINUX_X64)

            if get(lowered, 0) != vm.FLOW_OK {
              out get(linked, 0)
              out get(linked, 1)
              out get(low, 0)
              out get(low, 1)
              out get(lowered, 0)
              out get(lowered, 1)
              stop
            }

            VTime image = get(abi.decode_image_report(get(lowered, 1)), 1)
            VTime target = get(image, 1)
            VTime pool = get(image, 2)
            VTime opcodes = []
            VTime mutation_targets = []

            pick(get(image, 3)): instruction {
              add(opcodes, get(instruction, 0))

              if get(instruction, 0) == abi.OP_CALL_BUILTIN {
                VTime builtin_name = get(abi.BUILTINS, get(instruction, 1))

                if (builtin_name == "add") or (builtin_name == "pop") {
                  add(mutation_targets, abi.pool_value(pool, get(get(instruction, 3), 0)))
                }

                if builtin_name == "set" {
                  add(mutation_targets, abi.pool_value(pool, get(get(instruction, 3), 0)))
                }
              }
            }

            pick(get(image, 4)): function {
              pick(get(function, 3)): instruction {
                add(opcodes, get(instruction, 0))
              }
            }

            VTime missing = []
            VTime opcode = 0

            while (opcode < len(abi.OPCODE_NAMES)) (-1) {
              if checker.value_exists(opcodes, opcode) != true {
                add(missing, opcode)
              }

              opcode += 1
            }

            out get(linked, 0)
            out get(lowered, 0)
            out abi.image_is_valid(image)
            out len(missing)
            out join(mutation_targets, ",")
            out get(target, 3)
            out get(target, 4)
            out get(target, 7)
            "#,
        )
        .unwrap();

        assert_eq!(output, "OKOKtrue0items,items,itemselfsysv640");
    }

    #[test]
    fn source_runtime_native_abi_codec_rejects_malformed_images_prelude() {
        let output = run_source_with_prelude(
            r#"
            VTime linked = bootstrap.linked_artifact_report("out 1")
            VTime low = native.lower_linked_artifact_report(get(linked, 1))
            VTime lowered = abi.lower_encoded_report(get(low, 1), abi.TARGET_WINDOWS_X64)
            VTime encoded = get(lowered, 1)
            VTime image = get(abi.decode_image_report(encoded), 1)
            VTime target = get(image, 1)
            VTime pool = get(image, 2)
            VTime entry = get(image, 3)
            VTime functions = get(image, 4)
            VTime manifest = get(image, 5)
            VTime duplicate_pool = pool[:]
            add(duplicate_pool, get(pool, 0))

            VTime bad_target = [abi.IMAGE_MAGIC, [99, "bad", "x86_64", "coff", "win64", 8, 16, 32, ["rcx"]], pool, entry, functions, manifest]
            VTime bad_pool = [abi.IMAGE_MAGIC, target, duplicate_pool, entry, functions, manifest]
            VTime bad_pool_entry = [abi.IMAGE_MAGIC, target, [[99, "bad"]], entry, functions, manifest]
            VTime bad_ref = [abi.IMAGE_MAGIC, target, pool, [[abi.OP_CONST, len(pool)], [abi.OP_OUT]], functions, manifest]
            VTime bad_name_ref = [abi.IMAGE_MAGIC, target, pool, [[abi.OP_LOAD, 0], [abi.OP_DROP]], functions, manifest]
            VTime bad_label = [abi.IMAGE_MAGIC, target, pool, [[abi.OP_JUMP, 7]], functions, manifest]
            VTime bad_slot = [abi.IMAGE_MAGIC, target, pool, [[abi.OP_CALL_SLOT, 0, 0], [abi.OP_DROP]], functions, manifest]
            VTime underflow = [abi.IMAGE_MAGIC, target, pool, [[abi.OP_OUT]], functions, manifest]
            VTime residue = [abi.IMAGE_MAGIC, target, pool, [[abi.OP_CONST, 0]], functions, manifest]
            VTime bad_builtin = [abi.IMAGE_MAGIC, target, pool, [[abi.OP_CONST, 0], [abi.OP_CONST, 0], [abi.OP_CALL_BUILTIN, abi.index_of(abi.BUILTINS, "len"), 2, [-1, -1]], [abi.OP_DROP]], functions, manifest]
            VTime invalid_images = [bad_target, bad_pool, bad_pool_entry, bad_ref, bad_name_ref, bad_label, bad_slot, underflow, residue, bad_builtin]

            out get(lowered, 0)
            out abi.image_is_valid(image)

            pick(invalid_images): invalid_image {
              out abi.image_is_valid(invalid_image)
              out get(abi.encode_image_report(invalid_image), 0)
            }

            VTime bad_ref_text = join([abi.HEADER, artifact.encode_node(artifact.wrap_value(bad_ref))], "")
            out get(abi.lower_encoded_report(get(low, 1), "unknown-target"), 0)
            out get(abi.lower_encoded_report(get(low, 1), "unknown-target"), 1)
            out get(abi.decode_image_report("BAD"), 0)
            out get(abi.decode_image_report("BAD"), 1)
            out get(abi.decode_image_report(join([encoded, "x"], "")), 0)
            out get(abi.decode_image_report(join([encoded, "x"], "")), 1)
            out get(abi.decode_image_report(bad_ref_text), 0)
            out get(abi.decode_image_report(bad_ref_text), 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKtruefalseFAILfalseFAILfalseFAILfalseFAILfalseFAILfalseFAILfalseFAILfalseFAILfalseFAILfalseFAILFAILunsupported native target: unknown-targetFAILinvalid native ABI headerFAILtrailing native ABI dataFAILinvalid native ABI image"
        );
    }

    #[test]
    fn source_runtime_emits_windows_and_linux_x64_assembly_prelude() {
        let output = run_source_with_prelude(
            r##"
            AVStr source = "func anys VTime increment(anys VTime value) { \nreturn value + 1 \n} \nAVStr text = \"AЖ🙂\" \nout text \nout increment(41)"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime low = native.lower_linked_artifact_report(get(linked, 1))
            VTime windows_abi = abi.lower_encoded_report(get(low, 1), abi.TARGET_WINDOWS_X64)
            VTime linux_abi = abi.lower_encoded_report(get(low, 1), abi.TARGET_LINUX_X64)
            VTime windows = assembly.emit_encoded_report(get(windows_abi, 1))
            VTime linux = assembly.emit_encoded_report(get(linux_abi, 1))
            VTime windows_text = get(windows, 1)
            VTime linux_text = get(linux, 1)

            out get(linked, 0)
            out get(windows, 0)
            out get(linux, 0)
            out contains(windows_text, "# APLASM1 runtime-abi=2 target=x86_64-pc-windows-msvc")
            out contains(windows_text, ".def apl_program_entry; .scl 2; .type 32; .endef")
            out contains(windows_text, "sub rsp, 40")
            out contains(windows_text, "mov r12, rcx")
            out contains(windows_text, ".section .rdata,\"dr\"")
            out contains(windows_text, ".byte 65, 208, 150, 240, 159, 153, 130")
            out contains(windows_text, "call apl_fn_0")
            out contains(windows_text, "call apl_rt_function_enter")
            out contains(windows_text, "call apl_rt_finish")
            out contains(linux_text, "# APLASM1 runtime-abi=2 target=x86_64-unknown-linux-gnu")
            out contains(linux_text, ".type apl_program_entry, @function")
            out contains(linux_text, "sub rsp, 8")
            out contains(linux_text, "mov r12, rdi")
            out contains(linux_text, ".section .rodata")
            out contains(linux_text, ".section .note.GNU-stack,\"\",@progbits")
            "##,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKOKtruetruetruetruetruetruetruetruetruetruetruetruetruetruetrue"
        );
    }

    #[test]
    fn source_runtime_x64_assembly_covers_complete_abi_surface_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "func anys VTime echo(anys VTime value) { \nreturn value \n} \nfunc anys VTime abort() { \nreturn(ERR=[\"never\"][7]) \n} \nAVInt x = input \nAVInt named = input sample \nAVFloat ratio = 2.5 \nASVStr hidden = secret input \nAVBool same = x =self= \nAVStr type_name = \"\" \nAVStr protection = \"\" \ntype_name, protection = info(x) \nList items = [1:ASV, 2] \nVTime first = items[0] \nVTime part = items[:] \nVTime neg = -x \nx += 1 \nadd(items, 3) \nVTime last = pop(items) \nVTime returned = echo(neg + 2) \necho(x) \nif false { \nfail \"never\" \nabort() \n} \nwhile (x < 3) (4) { \nx += 1 \nif x == 2 { \ncontinue \n} \nbreak \n} \npick([1, 2]): item { \nif item == 1 { \ncontinue \n} \nbreak \n} \nsecretup(x) \nout \"ok\" \nstop"
            VTime linked = bootstrap.linked_artifact_report(source)
            VTime low = native.lower_linked_artifact_report(get(linked, 1))
            VTime lowered = abi.lower_encoded_report(get(low, 1), abi.TARGET_WINDOWS_X64)
            VTime emitted = assembly.emit_encoded_report(get(lowered, 1))
            VTime text = get(emitted, 1)
            VTime expected = [
              "call apl_rt_push_const", "call apl_rt_push_none", "call apl_rt_input",
              "call apl_rt_secret_input", "call apl_rt_load", "call apl_rt_unary",
              "call apl_rt_binary", "call apl_rt_builtin_add", "call apl_rt_builtin_pop",
              "call apl_fn_0", "call apl_rt_list", "call apl_rt_index", "call apl_rt_slice",
              "call apl_rt_self", "call apl_rt_tag", "call apl_rt_declare",
              "call apl_rt_declare_list", "call apl_rt_declare_vtime", "call apl_rt_assign",
              "call apl_rt_info_assign", "call apl_rt_drop", "call apl_rt_secretup",
              "call apl_rt_out", "call apl_rt_stop", "call apl_rt_fail", "call apl_rt_error_return",
              "call apl_rt_return", "call apl_rt_branch_false", "call apl_rt_scope_enter",
              "call apl_rt_scope_exit", "call apl_rt_unwind", "call apl_rt_loop_enter",
              "call apl_rt_loop_check", "call apl_rt_loop_exit", "call apl_rt_pick_enter",
              "call apl_rt_pick_next", "call apl_rt_pick_exit", "call apl_rt_function_enter",
              "call apl_rt_finish", ".Lapl_block_entry_", "jmp .Lapl_block_entry_",
              ".Lapl_targets_entry_", ".Lapl_params_0", ".quad .Lapl_pool_"
            ]
            VTime missing = []

            pick(expected): fragment {
              if contains(text, fragment) != true {
                add(missing, fragment)
              }
            }

            VTime builtin_index = 0
            VTime bad_builtin_symbols = 0

            while (builtin_index < len(abi.BUILTINS)) (-1) {
              VTime expected_symbol = join(["apl_rt_builtin_", get(abi.BUILTINS, builtin_index)], "")

              if assembly.builtin_symbol(builtin_index) != expected_symbol {
                bad_builtin_symbols += 1
              }

              builtin_index += 1
            }

            out get(linked, 0)
            out get(lowered, 0)
            out get(emitted, 0)
            out len(missing)
            out bad_builtin_symbols
            out get(assembly.emit_encoded_report("BAD"), 0)
            out get(assembly.emit_encoded_report("BAD"), 1)
            out get(assembly.emit_image_report(1), 0)
            out get(assembly.emit_image_report(1), 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKOK00FAILinvalid native ABI headerFAILinvalid native ABI image"
        );
    }

    #[test]
    fn source_runtime_round_trips_linked_apl_artifacts_prelude() {
        let output = run_source_with_prelude(
            r#"
            VTime quote = char(34)
            AVStr source = "func anys VTime say() { \nreturn echo(\"a:b,[x]\")[::-1] \n} \nfunc anys VTime echo(anys VTime x) { \nreturn x \n} \nout say() \nAVInt x = input \nout echo(x) + 1 \nout 2.5 \nout true \nout NONE"

            VTime encoded_report = bootstrap.linked_artifact_report(source)
            VTime encoded = get(encoded_report, 1)
            VTime loaded_report = bootstrap.load_linked_artifact_report(encoded)
            VTime loaded = get(loaded_report, 1)
            VTime entry_call = get(get(get(loaded, 1), 0), 1)
            VTime say_expr = get(get(get(get(loaded, 2), 2), 0), 0)[1]
            VTime say_call = get(say_expr, 1)
            VTime run_report = bootstrap.run_linked_artifact_with_input_report(encoded, ["4"])
            VTime encoded_again = artifact.encode_loaded(loaded)
            VTime bad_header = bootstrap.load_linked_artifact_report("BAD")
            VTime trailing = bootstrap.load_linked_artifact_report(join([encoded, "x"], ""))
            VTime truncated = bootstrap.load_linked_artifact_report(encoded[:len(encoded)-1])
            VTime wrong_type = bootstrap.load_linked_artifact_report(NONE)
            VTime bad_slot_image = ["APLLOAD2", [["OUT", ["CALL_SLOT", 9, []]]], [[], [], [], true]]
            VTime bad_slot_encoded = join([artifact.HEADER, artifact.encode_node(artifact.wrap_loaded(bad_slot_image))], "")
            VTime bad_slot_load = bootstrap.load_linked_artifact_report(bad_slot_encoded)
            VTime bad_slot_encode = artifact.encode_loaded_report(bad_slot_image)
            VTime bad_builtin_image = ["APLLOAD2", [["OUT", ["CALL", "len", []]]], [[], [], [], true]]
            VTime bad_builtin_encoded = join([artifact.HEADER, artifact.encode_node(artifact.wrap_loaded(bad_builtin_image))], "")
            VTime bad_builtin_load = bootstrap.load_linked_artifact_report(bad_builtin_encoded)
            VTime bad_functions_image = ["APLLOAD2", [], [["f"], [[]], [], true]]
            VTime bad_functions_encoded = join([artifact.HEADER, artifact.encode_node(artifact.wrap_loaded(bad_functions_image))], "")
            VTime bad_functions_load = bootstrap.load_linked_artifact_report(bad_functions_encoded)

            out get(encoded_report, 0)
            out encoded[:len(artifact.HEADER)]
            out get(loaded_report, 0)
            out get(loaded, 0)
            out ir.expr_opcode(entry_call)
            out get(entry_call, 1)
            out ir.expr_opcode(say_call)
            out get(say_call, 1)
            out encoded_again == encoded
            out get(run_report, 0)
            out get(get(run_report, 1), 0)
            out get(get(run_report, 1), 1)
            out get(get(run_report, 1), 2)
            out get(get(run_report, 1), 3)
            out get(get(run_report, 1), 4)
            out get(bad_header, 0)
            out get(bad_header, 1)
            out get(trailing, 0)
            out get(trailing, 1)
            out get(truncated, 0)
            out get(wrong_type, 0)
            out get(wrong_type, 1)
            out get(bad_slot_load, 0)
            out get(bad_slot_load, 1)
            out get(bad_slot_encode, 0)
            out get(bad_slot_encode, 1)
            out get(bad_builtin_load, 0)
            out get(bad_builtin_load, 1)
            out get(bad_functions_load, 0)
            out get(bad_functions_load, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKAPLLINK3:OKAPLLOAD2CALL_SLOT0CALL_SLOT1trueOK]x[,b:a52.5trueNONEFAILinvalid linked artifact headerFAILtrailing linked artifact dataFAILFAILinvalid linked artifact headerFAILinvalid linked artifact imageFAILinvalid loaded imageFAILinvalid linked artifact imageFAILinvalid linked artifact image"
        );
    }

    #[test]
    fn source_runtime_migrates_legacy_linked_artifacts_and_validates_manifests_prelude() {
        let output = run_source_with_prelude(
            r#"
            VTime loaded = get(bootstrap.loaded_image_report("out 7"), 1)
            VTime legacy = join([artifact.LEGACY_HEADER, artifact.encode_node(artifact.wrap_loaded(loaded))], "")
            VTime legacy_load = bootstrap.load_linked_artifact_report(legacy)
            VTime legacy_manifest = bootstrap.linked_artifact_manifest_report(legacy)
            VTime legacy_run = bootstrap.run_linked_artifact_report(legacy)
            VTime migrated = artifact.encode_loaded(get(legacy_load, 1))
            VTime migrated_manifest = bootstrap.linked_artifact_manifest(migrated)
            VTime valid_manifest = [linker.MANIFEST_MAGIC, [["base", []]]]
            VTime bad_manifest = [linker.MANIFEST_MAGIC, [["math", []]]]
            VTime loaded_with_manifest = [get(loaded, 0), get(loaded, 1), get(loaded, 2), valid_manifest]
            VTime missing_manifest_v3 = join([artifact.HEADER, artifact.encode_node(artifact.wrap_loaded(loaded))], "")
            VTime extra_manifest_v2 = join([artifact.LEGACY_HEADER, artifact.encode_node(artifact.wrap_loaded(loaded_with_manifest))], "")
            VTime invalid_manifest_v3 = join([artifact.HEADER, artifact.encode_node(artifact.wrap_loaded([get(loaded, 0), get(loaded, 1), get(loaded, 2), bad_manifest]))], "")
            VTime duplicate_library_manifest = [linker.MANIFEST_MAGIC, [["base", []], ["math", []], ["math", []]]]
            VTime duplicate_exclusion_manifest = [linker.MANIFEST_MAGIC, [["base", ["len", "len"]]]]
            VTime duplicate_library_v3 = join([artifact.HEADER, artifact.encode_node(artifact.wrap_loaded([get(loaded, 0), get(loaded, 1), get(loaded, 2), duplicate_library_manifest]))], "")
            VTime duplicate_exclusion_v3 = join([artifact.HEADER, artifact.encode_node(artifact.wrap_loaded([get(loaded, 0), get(loaded, 1), get(loaded, 2), duplicate_exclusion_manifest]))], "")
            VTime missing_manifest_load = bootstrap.load_linked_artifact_report(missing_manifest_v3)
            VTime extra_manifest_load = bootstrap.load_linked_artifact_report(extra_manifest_v2)
            VTime invalid_manifest_load = bootstrap.load_linked_artifact_report(invalid_manifest_v3)
            VTime duplicate_library_load = bootstrap.load_linked_artifact_report(duplicate_library_v3)
            VTime duplicate_exclusion_load = bootstrap.load_linked_artifact_report(duplicate_exclusion_v3)

            out legacy[:len(artifact.LEGACY_HEADER)]
            out get(legacy_load, 0)
            out get(legacy_manifest, 0)
            out get(legacy_manifest, 1) == NONE
            out get(legacy_run, 0)
            out get(get(legacy_run, 1), 0)
            out migrated[:len(artifact.HEADER)]
            out get(get(get(migrated_manifest, 1), 0), 0)
            out get(missing_manifest_load, 0)
            out get(missing_manifest_load, 1)
            out get(extra_manifest_load, 0)
            out get(extra_manifest_load, 1)
            out get(invalid_manifest_load, 0)
            out get(invalid_manifest_load, 1)
            out get(duplicate_library_load, 0)
            out get(duplicate_library_load, 1)
            out get(duplicate_exclusion_load, 0)
            out get(duplicate_exclusion_load, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "APLLINK2:OKOKtrueOK7APLLINK3:baseFAILinvalid linked artifact imageFAILinvalid linked artifact imageFAILinvalid linked artifact imageFAILinvalid linked artifact imageFAILinvalid linked artifact image"
        );
    }

    #[test]
    fn source_runtime_links_relocatable_apl_modules_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr module_source = "AVInt module.answer = 40 \nList module.values = [2] \nfunc anys VTime module.add_one(anys VTime value) { \nreturn value + 1 \n} \nfunc anys VTime module.total() { \nreturn module.add_one(module.answer) + get(module.values, 0) - 1 \n} \nfunc anys VTime module.later(anys VTime value) { \nreturn value + 100 \n}"
            VTime module_report = bootstrap.module_report(module_source)
            VTime encoded_module = get(module_report, 1)
            VTime loaded_module = bootstrap.load_module_report(encoded_module)
            VTime linked_report = bootstrap.linked_artifact_with_module_report(encoded_module, "out module.answer \nout get(module.values, 0) \nout module.total()")
            VTime run_report = bootstrap.run_linked_artifact_report(get(linked_report, 1))
            VTime later_linked_report = bootstrap.linked_artifact_with_module_report(encoded_module, "out module.later(1)")
            VTime later_run_report = bootstrap.run_linked_artifact_report(get(later_linked_report, 1))
            VTime unknown_report = bootstrap.linked_artifact_with_module_report(encoded_module, "out module.missing(1)")
            VTime duplicate_report = bootstrap.linked_artifact_with_module_report(encoded_module, "AVInt module.answer = 1")
            VTime bad_header = bootstrap.load_module_report("BAD")
            VTime prelinked_program = [["OUT", ["CALL_SLOT", 0, []]], ["FUNC", "f", [], [["RETURN", ["LITERAL", "Int", 1]]]]]
            VTime prelinked_encode = artifact.encode_module_report(prelinked_program)
            VTime prelinked_image = artifact.node_list([
              artifact.node_str("APLMOD2"),
              artifact.wrap_program(prelinked_program),
              artifact.wrap_symbol_table([["f", "Func", 0]])
            ])
            VTime prelinked_text = join([artifact.MODULE_HEADER, artifact.encode_node(prelinked_image)], "")
            VTime prelinked_load = bootstrap.load_module_report(prelinked_text)
            VTime module_image = get(loaded_module, 1)
            VTime legacy_image = artifact.node_list([
              artifact.node_str("APLMOD1"),
              artifact.wrap_program(artifact.module_program(module_image)),
              artifact.wrap_str_list(["module.add_one", "module.total", "module.later"]),
              artifact.wrap_int_list([1, 0, 1])
            ])
            VTime legacy_text = join([artifact.MODULE_HEADER_V1, artifact.encode_node(legacy_image)], "")
            VTime legacy_load = bootstrap.load_module_report(legacy_text)

            out get(module_report, 0)
            out encoded_module[:len(artifact.MODULE_HEADER)]
            out get(loaded_module, 0)
            out get(linked_report, 0)
            out get(run_report, 0)
            out get(get(run_report, 1), 0)
            out get(get(run_report, 1), 1)
            out get(get(run_report, 1), 2)
            out get(later_linked_report, 0)
            out get(later_run_report, 0)
            out get(get(later_run_report, 1), 0)
            out get(unknown_report, 0)
            out get(unknown_report, 1)
            out get(duplicate_report, 0)
            out get(duplicate_report, 1)
            out get(bad_header, 0)
            out get(bad_header, 1)
            out get(prelinked_encode, 0)
            out get(prelinked_encode, 1)
            out get(prelinked_load, 0)
            out get(prelinked_load, 1)
            out get(legacy_load, 0)
            out get(get(legacy_load, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKAPLMOD3:OKOKOK40242OKOK101FAILsemantic error at 1:1: unknown function `module.missing`FAILsemantic error at 1:1: duplicate name `module.answer`FAILinvalid module artifact headerFAILmodule program is already linkedFAILinvalid module artifact imageOKAPLMOD1"
        );
    }

    #[test]
    fn source_runtime_links_named_libraries_over_precompiled_base_module_prelude() {
        let output = run_source_with_prelude(
            r#"
            VTime base_report = bootstrap.module_report("func anys VTime base.one() { \nreturn 1 \n}")
            VTime math_report = bootstrap.module_report("func anys VTime math.hidden(anys VTime value) { \nreturn value + 1 \n} \nfunc anys VTime math.answer() { \nreturn math.hidden(40) \n}")
            VTime libraries = [["math", get(math_report, 1)]]
            VTime linked = bootstrap.linked_artifact_with_module_and_libraries_report(get(base_report, 1), libraries, "include >> math \nexclude \"hidden\" << math \nout base.one() \nout math.answer()")
            VTime manifest_report = bootstrap.linked_artifact_manifest_report(get(linked, 1))
            VTime manifest = get(manifest_report, 1)
            VTime run = bootstrap.run_linked_artifact_report(get(linked, 1))
            VTime excluded = bootstrap.linked_artifact_with_module_and_libraries_report(get(base_report, 1), libraries, "include >> math \nexclude \"hidden\" << math \nout math.hidden(1)")
            VTime missing_include = bootstrap.linked_artifact_with_module_and_libraries_report(get(base_report, 1), libraries, "out math.answer()")

            out get(linked, 0)
            out get(linked, 1)[:len(artifact.HEADER)]
            out get(manifest_report, 0)
            out get(manifest, 0)
            out get(get(get(manifest, 1), 0), 0)
            out len(get(manifest, 1))
            out get(get(get(manifest, 1), 1), 0)
            out get(get(get(get(manifest, 1), 1), 1), 0)
            out get(run, 0)
            out get(get(run, 1), 0)
            out get(get(run, 1), 1)
            out get(excluded, 0)
            out get(excluded, 1)
            out get(missing_include, 0)
            out get(missing_include, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKAPLLINK3:OKAPLMAN1base2mathmath.hiddenOK141FAILsemantic error at 3:1: excluded symbol `math.hidden` from library `math`FAILsemantic error at 1:1: unknown function `math.answer`"
        );
    }

    #[test]
    fn source_runtime_preserves_protection_across_apl_modules_prelude() {
        let output = run_source_with_prelude(
            r#"
            VTime secret_list_report = bootstrap.module_report("List module.items = [1:ASV]")
            VTime secret_list_text = get(secret_list_report, 1)
            VTime secret_list_image = get(bootstrap.load_module_report(secret_list_text), 1)
            VTime secret_list_symbols = artifact.module_symbols(secret_list_image)
            VTime secret_list_link = bootstrap.linked_artifact_with_module_report(secret_list_text, "out get(module.items, 0)")
            VTime secret_list_run = bootstrap.run_linked_artifact_report(get(secret_list_link, 1))

            VTime promoted_report = bootstrap.module_report("AVInt module.value = 1 \nsecretup(module.value)")
            VTime promoted_text = get(promoted_report, 1)
            VTime promoted_image = get(bootstrap.load_module_report(promoted_text), 1)
            VTime promoted_symbols = artifact.module_symbols(promoted_image)
            VTime promoted_link = bootstrap.linked_artifact_with_module_report(promoted_text, "out module.value")

            VTime legacy_program = artifact.module_program(secret_list_image)
            VTime legacy_image = artifact.node_list([
              artifact.node_str("APLMOD2"),
              artifact.wrap_program(legacy_program),
              artifact.wrap_symbol_table(artifact.program_symbols(legacy_program))
            ])
            VTime legacy_text = join([artifact.MODULE_HEADER_V2, artifact.encode_node(legacy_image)], "")
            VTime legacy_report = bootstrap.load_module_report(legacy_text)
            VTime legacy_symbols = artifact.module_symbols(get(legacy_report, 1))

            VTime invalid_name_program = [["DECL", "AVInt", "bad?name", ["LITERAL", "Int", 1]]]
            VTime invalid_name_image = artifact.node_list([
              artifact.node_str("APLMOD3"),
              artifact.wrap_program(invalid_name_program),
              artifact.wrap_symbol_table([["bad?name", "Absolute", "AVInt", "AV"]])
            ])
            VTime invalid_name_text = join([artifact.MODULE_HEADER, artifact.encode_node(invalid_name_image)], "")
            VTime invalid_name_report = bootstrap.load_module_report(invalid_name_text)

            out secret_list_text[:len(artifact.MODULE_HEADER)]
            out get(get(secret_list_symbols, 0), 3)
            out get(secret_list_link, 0)
            out get(secret_list_run, 0)
            out get(get(secret_list_run, 1), 0)
            out get(get(promoted_symbols, 0), 3)
            out get(promoted_link, 0)
            out get(promoted_link, 1)
            out get(legacy_report, 0)
            out get(get(legacy_symbols, 0), 3)
            out get(invalid_name_report, 0)
            out get(invalid_name_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "APLMOD3:ASVOKOKDENIEDASVFAILsemantic error at 1:1: secret expression denied `out`OKSASVFAILinvalid module artifact image"
        );
    }

    #[test]
    fn source_runtime_uses_apl_checker_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr ok_source = "AVInt x = 1 \nList items = [x] \nfunc anys VTime done() { \nreturn x \n} \nout done()"
            AVStr duplicate_var = "AVInt x = 1 \nAVStr x = 2 \nout x"
            AVStr duplicate_func = "func anys VTime dup() { \nreturn 1 \n} \nfunc anys VTime dup() { \nreturn 2 \n} \nout dup()"
            AVStr nested_duplicate = "AVInt x = 1 \nif true { \nAVInt x = 2 \n} \nout x"
            AVStr nested_func_duplicate = "func anys VTime dup() { \nreturn 1 \n} \nif true { \nfunc anys VTime dup() { \nreturn 2 \n} \n} \nout dup()"

            VTime ok_report = bootstrap.compile_report(ok_source)
            VTime var_report = bootstrap.compile_report(duplicate_var)
            VTime func_report = bootstrap.compile_report(duplicate_func)
            VTime nested_report = bootstrap.compile_report(nested_duplicate)
            VTime nested_func_report = bootstrap.compile_report(nested_func_duplicate)

            out get(ok_report, 0)
            out ir.opcode(get(get(ok_report, 1), 0))
            out get(var_report, 0)
            out get(var_report, 1)
            out get(func_report, 0)
            out get(func_report, 1)
            out get(nested_report, 0)
            out get(nested_report, 1)
            out get(nested_func_report, 0)
            out get(nested_func_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKDECLFAILsemantic error at 2:1: duplicate name `x`FAILsemantic error at 4:1: duplicate name `dup`FAILsemantic error at 3:1: duplicate name `x`FAILsemantic error at 5:1: duplicate name `dup`"
        );
    }

    #[test]
    fn source_runtime_apl_checker_scopes_vtime_names() {
        let output = run_source_with_prelude(
            r#"
            AVStr scoped_source = "func anys VTime first(anys VTime value) { \nVTime text = value \nif true { \nVTime local = text \ntext = local \n} \nreturn text \n} \nfunc anys VTime second(anys VTime value) { \nVTime text = value \nwhile (false) (-1) { \nVTime local = text \n} \npick([value]): item { \nVTime local = item \n} \nreturn text \n} \nout first(1) \nout second(2)"
            AVStr leaked_source = "func anys VTime make() { \nVTime local = 1 \nreturn local \n} \nout local"
            VTime scoped_report = bootstrap.compile_report(scoped_source)
            VTime leaked_report = bootstrap.compile_report(leaked_source)

            out get(scoped_report, 0)
            out get(leaked_report, 0)
            out get(leaked_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKFAILsemantic error at 5:1: unknown variable `local`"
        );
    }

    #[test]
    fn source_runtime_checker_rejects_unknown_mutation_targets_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr missing_assign = "missing = 1 \nout missing"
            AVStr list_assign = "List items = [] \nitems = 1"
            AVStr func_assign = "func anys VTime worker_func() { \nreturn 1 \n} \nworker_func = 2"
            AVStr secret_compound = "ASVInt hidden = 1 \nhidden += 1"
            AVStr string_compound = "AVStr text = \"\" \ntext += 1"
            AVStr vtime_compound = "VTime temp = 1 \ntemp += 1 \nout temp"
            AVStr missing_secretup = "secretup(missing)"
            AVStr list_secretup = "List items = [] \nsecretup(items)"
            AVStr missing_info_target = "AVStr level = \"\" \ntyp, level = info(level)"
            AVStr bad_info_target = "AVInt typ = 1 \nAVStr level = \"\" \ntyp, level = info(typ)"
            AVStr missing_info_source = "AVStr typ = \"\" \nAVStr level = \"\" \ntyp, level = info(missing)"

            VTime assign_report = bootstrap.compile_report(missing_assign)
            VTime list_assign_report = bootstrap.compile_report(list_assign)
            VTime func_assign_report = bootstrap.compile_report(func_assign)
            VTime secret_compound_report = bootstrap.compile_report(secret_compound)
            VTime string_compound_report = bootstrap.compile_report(string_compound)
            VTime vtime_compound_report = bootstrap.run_report(vtime_compound)
            VTime secretup_report = bootstrap.compile_report(missing_secretup)
            VTime list_report = bootstrap.compile_report(list_secretup)
            VTime info_target_report = bootstrap.compile_report(missing_info_target)
            VTime bad_info_report = bootstrap.compile_report(bad_info_target)
            VTime info_source_report = bootstrap.compile_report(missing_info_source)

            out get(assign_report, 0)
            out get(assign_report, 1)
            out get(list_assign_report, 0)
            out get(list_assign_report, 1)
            out get(func_assign_report, 0)
            out get(func_assign_report, 1)
            out get(secret_compound_report, 0)
            out get(secret_compound_report, 1)
            out get(string_compound_report, 0)
            out get(string_compound_report, 1)
            out get(vtime_compound_report, 0)
            out get(get(vtime_compound_report, 1), 0)
            out get(secretup_report, 0)
            out get(secretup_report, 1)
            out get(list_report, 0)
            out get(list_report, 1)
            out get(info_target_report, 0)
            out get(info_target_report, 1)
            out get(bad_info_report, 0)
            out get(bad_info_report, 1)
            out get(info_source_report, 0)
            out get(info_source_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "FAILsemantic error at 1:1: unknown assignment target `missing`FAILsemantic error at 2:1: invalid assignment target `items`FAILsemantic error at 4:1: invalid assignment target `worker_func`FAILsemantic error at 2:1: invalid compound assignment target `hidden`FAILsemantic error at 2:1: invalid compound assignment target `text`OK2FAILsemantic error at 1:1: unknown secretup target `missing`FAILsemantic error at 2:1: invalid secretup target `items`FAILsemantic error at 2:1: unknown info target `typ`FAILsemantic error at 3:1: invalid info target `typ`FAILsemantic error at 3:1: unknown info source `missing`"
        );
    }

    #[test]
    fn source_runtime_checker_rejects_unknown_expression_refs_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid = "AVInt x = 1 \nVTime y = x + 1 \nout y"
            AVStr missing_out = "out missing"
            AVStr missing_decl = "AVInt x = missing"
            AVStr missing_assignment_value = "AVInt x = 1 \nx = missing"
            AVStr missing_list = "List items = [missing]"
            AVStr missing_if = "if missing { \nout 1 \n}"
            AVStr bad_self = "VTime temp = 1 \nout temp =self="
            AVStr missing_slice = "List items = [1] \nVTime part = items[:missing]"

            VTime valid_report = bootstrap.run_report(valid)
            VTime out_report = bootstrap.compile_report(missing_out)
            VTime decl_report = bootstrap.compile_report(missing_decl)
            VTime assign_report = bootstrap.compile_report(missing_assignment_value)
            VTime list_report = bootstrap.compile_report(missing_list)
            VTime if_report = bootstrap.compile_report(missing_if)
            VTime self_report = bootstrap.compile_report(bad_self)
            VTime slice_report = bootstrap.compile_report(missing_slice)

            out get(valid_report, 0)
            out get(get(valid_report, 1), 0)
            out get(out_report, 0)
            out get(out_report, 1)
            out get(decl_report, 0)
            out get(decl_report, 1)
            out get(assign_report, 0)
            out get(assign_report, 1)
            out get(list_report, 0)
            out get(list_report, 1)
            out get(if_report, 0)
            out get(if_report, 1)
            out get(self_report, 0)
            out get(self_report, 1)
            out get(slice_report, 0)
            out get(slice_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OK2FAILsemantic error at 1:1: unknown variable `missing`FAILsemantic error at 1:1: unknown variable `missing`FAILsemantic error at 2:1: unknown variable `missing`FAILsemantic error at 1:1: unknown variable `missing`FAILsemantic error at 1:1: unknown variable `missing`FAILsemantic error at 2:1: invalid self target `temp`FAILsemantic error at 2:1: unknown variable `missing`"
        );
    }

    #[test]
    fn source_runtime_checker_validates_function_calls_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_forward = "out forward() \nfunc anys VTime forward() { \nreturn 7 \n}"
            AVStr builtin_ok = "out len([1, 2])"
            AVStr missing_func = "out missing()"
            AVStr var_as_func = "AVInt x = 1 \nout x()"
            AVStr bad_arity = "func anys VTime forward(anys VTime a) { \nreturn a \n} \nout forward()"
            AVStr missing_arg = "out len(missing)"
            AVStr builtin_missing = "out len()"
            AVStr builtin_extra = "out pow(2, 3, 4)"
            AVStr mutating_builtin_missing = "add()"

            VTime valid_report = bootstrap.run_report(valid_forward)
            VTime builtin_report = bootstrap.run_report(builtin_ok)
            VTime missing_func_report = bootstrap.compile_report(missing_func)
            VTime var_func_report = bootstrap.compile_report(var_as_func)
            VTime arity_report = bootstrap.compile_report(bad_arity)
            VTime missing_arg_report = bootstrap.compile_report(missing_arg)
            VTime builtin_missing_report = bootstrap.compile_report(builtin_missing)
            VTime builtin_extra_report = bootstrap.compile_report(builtin_extra)
            VTime mutating_builtin_report = bootstrap.compile_report(mutating_builtin_missing)

            out get(valid_report, 0)
            out get(get(valid_report, 1), 0)
            out get(builtin_report, 0)
            out get(get(builtin_report, 1), 0)
            out get(missing_func_report, 0)
            out get(missing_func_report, 1)
            out get(var_func_report, 0)
            out get(var_func_report, 1)
            out get(arity_report, 0)
            out get(arity_report, 1)
            out get(missing_arg_report, 0)
            out get(missing_arg_report, 1)
            out get(builtin_missing_report, 0)
            out get(builtin_missing_report, 1)
            out get(builtin_extra_report, 0)
            out get(builtin_extra_report, 1)
            out get(mutating_builtin_report, 0)
            out get(mutating_builtin_report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OK7OK2FAILsemantic error at 1:1: unknown function `missing`FAILsemantic error at 2:1: invalid function `x`FAILsemantic error at 4:1: wrong argument count `forward`FAILsemantic error at 1:1: unknown variable `missing`FAILsemantic error at 1:1: wrong argument count `len`FAILsemantic error at 1:1: wrong argument count `pow`FAILsemantic error at 1:1: wrong argument count `add`"
        );
    }

    #[test]
    fn source_runtime_checker_builtin_arities_match_verifier_prelude() {
        let output = run_source_with_prelude(
            r#"
            List binary_builtins = ["get", "split", "join", "contains", "pow", "add", "encode"]
            List unary_builtins = ["len", "ord", "char", "pop", "int", "float", "bool", "str", "bytes", "json"]
            List ternary_builtins = ["set"]
            List zero_builtins = ["timer_start", "timer_stop", "timer_elapsed"]
            AVBool builtin_arity_matches = true

            pick(binary_builtins): builtin_name {
              if checker.builtin_arity(builtin_name) != 2 {
                builtin_arity_matches = false
              }

              if checker.builtin_arity(builtin_name) != verifier.builtin_arity(builtin_name) {
                builtin_arity_matches = false
              }
            }

            pick(unary_builtins): builtin_name {
              if checker.builtin_arity(builtin_name) != 1 {
                builtin_arity_matches = false
              }

              if checker.builtin_arity(builtin_name) != verifier.builtin_arity(builtin_name) {
                builtin_arity_matches = false
              }
            }

            pick(ternary_builtins): builtin_name {
              if checker.builtin_arity(builtin_name) != 3 {
                builtin_arity_matches = false
              }

              if checker.builtin_arity(builtin_name) != verifier.builtin_arity(builtin_name) {
                builtin_arity_matches = false
              }
            }

            pick(zero_builtins): builtin_name {
              if checker.builtin_arity(builtin_name) != 0 {
                builtin_arity_matches = false
              }

              if checker.builtin_arity(builtin_name) != verifier.builtin_arity(builtin_name) {
                builtin_arity_matches = false
              }
            }

            out builtin_arity_matches
            out checker.builtin_arity("missing")
            "#,
        )
        .unwrap();

        assert_eq!(output, "true-1");
    }

    #[test]
    fn source_runtime_checker_validates_builtin_argument_types_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_static = "List values = [1] \nout len(values) \nout get(values, 0) \nout char(65) \nout pow(2, 3)"
            AVStr valid_dynamic = "VTime value = 1 \nout len(value) \nout split(value, value) \nout pow(value, value)"
            AVStr bad_len = "out len(1)"
            AVStr bad_get = "out get(1, 0)"
            AVStr bad_split = "out split(1, 2)"
            AVStr bad_join = "out join(1, 2)"
            AVStr bad_contains = "out contains(1, 2)"
            AVStr bad_ord = "out ord(1)"
            AVStr bad_char = "out char(true)"
            AVStr bad_pow = "out pow(true, 2)"
            AVStr bad_pop = "VTime value = pop(1)"
            AVStr bad_add = "AVInt value = 1 \nadd(value, 2)"

            List reports = [
              bootstrap.compile_report(valid_static),
              bootstrap.compile_report(valid_dynamic),
              bootstrap.compile_report(bad_len),
              bootstrap.compile_report(bad_get),
              bootstrap.compile_report(bad_split),
              bootstrap.compile_report(bad_join),
              bootstrap.compile_report(bad_contains),
              bootstrap.compile_report(bad_ord),
              bootstrap.compile_report(bad_char),
              bootstrap.compile_report(bad_pow),
              bootstrap.compile_report(bad_pop),
              bootstrap.compile_report(bad_add)
            ]

            pick(reports): report {
              out get(report, 0)

              if get(report, 0) == checker.STATUS_FAIL {
                out get(report, 1)
              }
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKFAILsemantic error at 1:1: len(value) requires Str, Bytes, List, or VTimeFAILsemantic error at 1:1: get(list, index) requires List and IntFAILsemantic error at 1:1: split(value, separator) requires Str and StrFAILsemantic error at 1:1: join(values, separator) requires List and StrFAILsemantic error at 1:1: contains(value, needle) requires Str and StrFAILsemantic error at 1:1: ord(value) requires StrFAILsemantic error at 1:1: char(value) requires IntFAILsemantic error at 1:1: pow(base, exponent) requires Int/Float valuesFAILsemantic error at 1:1: pop(list) requires ListFAILsemantic error at 2:1: add(list, value) requires List"
        );
    }

    #[test]
    fn source_runtime_checker_validates_list_mutation_contracts_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_pop = "List items = [1] \nVTime item = pop(items) \nout item"
            AVStr bad_expression_add = "List items = [1] \nVTime result = add(items, 2)"
            AVStr bad_temporary_add = "add([1], 2)"
            AVStr bad_temporary_pop = "VTime item = pop([1])"
            AVStr bad_vtime_out = "VTime items = [1] \nASVInt hidden = 2 \nadd(items, hidden) \nout items"

            List reports = [
              bootstrap.compile_report(valid_pop),
              bootstrap.compile_report(bad_expression_add),
              bootstrap.compile_report(bad_temporary_add),
              bootstrap.compile_report(bad_temporary_pop),
              bootstrap.compile_report(bad_vtime_out)
            ]

            pick(reports): report {
              out get(report, 0)

              if get(report, 0) == checker.STATUS_FAIL {
                out get(report, 1)
              }
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKFAILsemantic error at 2:1: add(list, value) is only valid as a statementFAILsemantic error at 1:1: add(list, value) requires a named List or VTime targetFAILsemantic error at 1:1: pop(list) requires a named List or VTime targetFAILsemantic error at 4:1: secret expression denied `out`"
        );
    }

    #[test]
    fn source_runtime_checker_tracks_prefixed_list_mutation_protection_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr bad_add_get = "SASVStr secret_value = \"hidden\" \nList values = [\"public\"] \nstd::add(values, secret_value) \nVTime selected = std::get(values, 1) \nout selected"
            AVStr bad_set_index = "SASVStr secret_value = \"hidden\" \nList values = [\"public\"] \nstd::set(values, 0, secret_value) \nVTime selected = values[0] \nout selected"
            AVStr bad_add_pop = "SASVStr secret_value = \"hidden\" \nList values = [\"public\"] \nstd::add(values, secret_value) \nVTime removed = std::pop(values) \nout removed"
            AVStr bad_alias_add = "SASVStr secret_value = \"hidden\" \nList values = [\"public\"] \nVTime alias = values \nstd::add(alias, secret_value) \nout std::get(values, 1)"
            AVStr bad_alias_set = "SASVStr secret_value = \"hidden\" \nList values = [\"public\"] \nVTime alias = values \nstd::set(alias, 0, secret_value) \nout std::get(values, 0)"
            AVStr bad_original_add = "SASVStr secret_value = \"hidden\" \nList values = [\"public\"] \nVTime alias = values \nstd::add(values, secret_value) \nout std::get(alias, 1)"
            List reports = [
              bootstrap.compile_report(bad_add_get),
              bootstrap.compile_report(bad_set_index),
              bootstrap.compile_report(bad_add_pop),
              bootstrap.compile_report(bad_alias_add),
              bootstrap.compile_report(bad_alias_set),
              bootstrap.compile_report(bad_original_add)
            ]

            pick(reports): report {
              if contains(get(report, 1), "secret expression denied") {
                out "DENIED"
              } else {
                out get(report, 0)
              }
            }

            List runtime_reports = [
              bootstrap.run_report(bad_add_get),
              bootstrap.run_report(bad_set_index),
              bootstrap.run_report(bad_alias_add),
              bootstrap.run_report(bad_alias_set),
              bootstrap.run_report(bad_original_add)
            ]
            pick(runtime_reports): runtime_report {
              out get(runtime_report, 0)
              out get(get(runtime_report, 1), 0)
            }
            "#,
        )
        .unwrap();

        // The checker permits indexed reads because list elements have their
        // own labels. Runtime reads deny secret elements; VTime list copies
        // keep mutations isolated from the original list.
        assert_eq!(output, "OKOKDENIEDOKOKOKOKDENIEDOKDENIEDOKNONEOKpublicOKNONE");
    }

    #[test]
    fn source_runtime_apl_vm_reports_zero_slice_step_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "List values = [1, 2, 3] \nVTime invalid = values[::0] \nout len(invalid)"
            VTime report = bootstrap.run_report(source)
            out get(report, 0)
            out get(get(report, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(output, "FAILzero slice step");
    }

    #[test]
    fn source_runtime_checker_validates_decl_and_assignment_types_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_exact = "AVInt integer = 1 \nAVFloat decimal = 1.0 \nAVBool flag = true \nAVStr text = str(1) \nAVBytes raw = bytes(text) \nAVJson document = json(text) \ninteger = 2 \ndecimal = 2.0 \nflag = false \ntext = str(2) \nraw = bytes(text) \ndocument = json(text)"
            AVStr valid_dynamic = "AVInt value = input \nvalue = NONE \nVTime dynamic = 1 \ndynamic = str(dynamic) \nvalue = dynamic"
            AVStr bad_int = "AVInt value = str(1)"
            AVStr bad_float = "AVFloat value = 1"
            AVStr bad_bool = "AVBool value = 1"
            AVStr bad_str = "AVStr value = 1"
            AVStr bad_bytes = "AVBytes value = str(1)"
            AVStr bad_json = "AVJson value = str(1)"
            AVStr bad_assignment = "AVInt value = 1 \nvalue = str(2)"
            AVStr bad_compound = "AVInt value = 1 \nvalue += 1.0"

            List reports = [
              bootstrap.compile_report(valid_exact),
              bootstrap.compile_report(valid_dynamic),
              bootstrap.compile_report(bad_int),
              bootstrap.compile_report(bad_float),
              bootstrap.compile_report(bad_bool),
              bootstrap.compile_report(bad_str),
              bootstrap.compile_report(bad_bytes),
              bootstrap.compile_report(bad_json),
              bootstrap.compile_report(bad_assignment),
              bootstrap.compile_report(bad_compound)
            ]

            pick(reports): report {
              out get(report, 0)

              if get(report, 0) == checker.STATUS_FAIL {
                out get(report, 1)
              }
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKFAILsemantic error at 1:1: type mismatch `value`: expected Int, got StrFAILsemantic error at 1:1: type mismatch `value`: expected Float, got IntFAILsemantic error at 1:1: type mismatch `value`: expected Bool, got IntFAILsemantic error at 1:1: type mismatch `value`: expected Str, got IntFAILsemantic error at 1:1: type mismatch `value`: expected Bytes, got StrFAILsemantic error at 1:1: type mismatch `value`: expected Json, got StrFAILsemantic error at 2:1: type mismatch `value`: expected Int, got StrFAILsemantic error at 2:1: type mismatch `value`: expected Int, got Float"
        );
    }

    #[test]
    fn source_runtime_checker_validates_expression_operand_types_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_exact = "AVInt integer = 1 \nAVFloat decimal = 1.0 \nAVBool flag = true \nAVInt sum = integer + 2 \nAVFloat quotient = decimal / 2.0 \nAVBool equal = integer == 1 \nAVBool ordered = decimal >= 1.0 \nAVBool logical = flag and true \nif flag { \nout integer \n} \nwhile (integer < 2) (1) { \ninteger += 1 \n} \npick([integer]): item { \nout item \n}"
            AVStr valid_dynamic = "VTime value = 1 \nVTime other = value + true \nVTime index = true \nVTime item = value[index] \nVTime part = value[index:index:index] \nif value { \nout other \n} \nwhile (value) (1) { \nvalue = false \n} \npick(value): picked { \nout picked \n}"
            AVStr bad_negate = "VTime value = -true"
            AVStr bad_not = "VTime value = not 1"
            AVStr bad_arithmetic_shape = "VTime value = 1 + 1.0"
            AVStr bad_arithmetic_type = "VTime value = bytes(1) + bytes(2)"
            AVStr bad_equality = "VTime value = 1 == bytes(1)"
            AVStr bad_ordered = "VTime value = 1 < 1.0"
            AVStr bad_logical = "VTime value = true and 1"
            AVStr bad_if = "if 1 { \nout 1 \n}"
            AVStr bad_while = "while (bytes(1)) (1) { \nout 1 \n}"
            AVStr bad_pick = "pick(1): item { \nout item \n}"
            AVStr bad_index_target = "VTime value = 1[0]"
            AVStr bad_index_value = "VTime value = [1][true]"
            AVStr bad_slice_target = "VTime value = true[:]"
            AVStr bad_slice_bound = "VTime value = [1][1.0:]"

            List reports = [
              bootstrap.compile_report(valid_exact),
              bootstrap.compile_report(valid_dynamic),
              bootstrap.compile_report(bad_negate),
              bootstrap.compile_report(bad_not),
              bootstrap.compile_report(bad_arithmetic_shape),
              bootstrap.compile_report(bad_arithmetic_type),
              bootstrap.compile_report(bad_equality),
              bootstrap.compile_report(bad_ordered),
              bootstrap.compile_report(bad_logical),
              bootstrap.compile_report(bad_if),
              bootstrap.compile_report(bad_while),
              bootstrap.compile_report(bad_pick),
              bootstrap.compile_report(bad_index_target),
              bootstrap.compile_report(bad_index_value),
              bootstrap.compile_report(bad_slice_target),
              bootstrap.compile_report(bad_slice_bound)
            ]

            pick(reports): report {
              out get(report, 0)

              if get(report, 0) == checker.STATUS_FAIL {
                out get(report, 1)
              }
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKFAILsemantic error at 1:1: invalid unary operation for BoolFAILsemantic error at 1:1: invalid unary operation for IntFAILsemantic error at 1:1: arithmetic requires matching Int or Float values, got Int and FloatFAILsemantic error at 1:1: arithmetic requires matching Int or Float values, got Bytes and BytesFAILsemantic error at 1:1: comparison requires matching types, got Int and BytesFAILsemantic error at 1:1: ordered comparison requires matching Int or Float values, got Int and FloatFAILsemantic error at 1:1: logical operation requires Bool values, got Bool and IntFAILsemantic error at 1:1: type mismatch `condition`: expected Bool, got IntFAILsemantic error at 1:1: type mismatch `condition`: expected Bool, got BytesFAILsemantic error at 1:1: pick requires Str, Bytes, List, or VTime, got IntFAILsemantic error at 1:1: index access requires Str, Bytes, List, or VTime, got IntFAILsemantic error at 1:1: index must be Int or VTime, got BoolFAILsemantic error at 1:1: slice requires Str, Bytes, List, or VTime, got BoolFAILsemantic error at 1:1: slice bounds must be Int or VTime, got Float"
        );
    }

    #[test]
    fn source_runtime_checker_validates_control_flow_context_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_function = "func anys VTime choose(anys VTime value) { \nif true { \nreturn value \n} \nreturn NONE \n} \nVTime result = choose(1)"
            AVStr valid_loops = "func anys VTime work() { \nwhile (true) (1) { \ncontinue \n} \npick([1]): item { \nbreak \n} \nreturn NONE \n}"
            AVStr valid_unlimited = "while (true) (-1) { \nbreak \n}"
            AVStr bad_return = "return NONE"
            AVStr bad_nested_return = "if true { \nreturn NONE \n}"
            AVStr bad_break = "break"
            AVStr bad_continue = "continue"
            AVStr bad_nested_break = "if true { \nbreak \n}"
            AVStr bad_function_break = "func anys VTime work() { \nbreak \n}"
            AVStr bad_limit = "while (true) (-2) { \nbreak \n}"
            AVStr bad_nested_function_break = "while (true) (1) { \nfunc anys VTime nested() { \nbreak \n} \n}"

            List reports = [
              bootstrap.compile_report(valid_function),
              bootstrap.compile_report(valid_loops),
              bootstrap.compile_report(valid_unlimited),
              bootstrap.compile_report(bad_return),
              bootstrap.compile_report(bad_nested_return),
              bootstrap.compile_report(bad_break),
              bootstrap.compile_report(bad_continue),
              bootstrap.compile_report(bad_nested_break),
              bootstrap.compile_report(bad_function_break),
              bootstrap.compile_report(bad_limit),
              bootstrap.compile_report(bad_nested_function_break)
            ]

            pick(reports): report {
              out get(report, 0)

              if get(report, 0) == checker.STATUS_FAIL {
                out get(report, 1)
              }
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKOKFAILsemantic error at 1:1: return outside functionFAILsemantic error at 2:1: return outside functionFAILsemantic error at 1:1: break outside loopFAILsemantic error at 1:1: continue outside loopFAILsemantic error at 2:1: break outside loopFAILsemantic error at 2:1: break outside loopFAILsemantic error at 1:1: invalid loop limit `-2`FAILsemantic error at 3:1: break outside loop"
        );
    }

    #[test]
    fn source_runtime_checker_validates_names_and_parameter_scopes_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_names = "AVInt alpha.beta_2 = 1 \nfunc anys VTime echo(anys VTime value) { \nreturn value \n} \nVTime result = echo(alpha.beta_2)"
            AVStr valid_shadow = "AVStr value = \"global\" \nfunc anys VTime increment(anys VTime value) { \nreturn value + 1 \n} \nfunc anys VTime apply(anys VTime increment) { \nreturn increment(increment) \n} \nout apply(1) \nout value"
            AVStr bad_symbol = "AVInt bad?name = 1"
            AVStr bad_leading_dot = "AVInt .hidden = 1"
            AVStr bad_reserved = "AVInt len = 1"
            AVStr bad_function = "func anys VTime bad?name(anys VTime value) { \nreturn value \n}"
            AVStr bad_duplicate_param = "func anys VTime duplicate(anys VTime value, anys VTime value) { \nreturn value \n}"
            AVStr bad_param = "func anys VTime identity(anys VTime bad?name) { return bad?name }"
            AVStr bad_pick_collision = "AVInt item = 1 \npick([1]): item { \nout item \n}"
            AVStr bad_pick_name = "pick([1]): bad?name { out bad?name }"
            AVStr bad_shadow_secretup = "AVInt value = 1 \nfunc anys VTime promote(anys VTime value) { \nsecretup(value) \n}"
            AVStr bad_shadow_self = "AVInt value = 1 \nfunc anys VTime same(anys VTime value) { \nreturn value =self= \n}"
            AVStr bad_function_value = "func anys VTime unit() { \nreturn 1 \n} \nout unit"

            VTime valid_names_report = bootstrap.compile_report(valid_names)
            VTime valid_shadow_report = bootstrap.run_report(valid_shadow)
            List bad_reports = [
              bootstrap.compile_report(bad_symbol),
              bootstrap.compile_report(bad_leading_dot),
              bootstrap.compile_report(bad_reserved),
              bootstrap.compile_report(bad_function),
              bootstrap.compile_report(bad_duplicate_param),
              bootstrap.compile_report(bad_param),
              bootstrap.compile_report(bad_pick_collision),
              bootstrap.compile_report(bad_pick_name),
              bootstrap.compile_report(bad_shadow_secretup),
              bootstrap.compile_report(bad_shadow_self),
              bootstrap.compile_report(bad_function_value)
            ]

            out get(valid_names_report, 0)
            out get(valid_shadow_report, 0)

            pick(get(valid_shadow_report, 1)): line {
              out line
            }

            pick(bad_reports): report {
              out get(report, 0)

              if get(report, 0) == checker.STATUS_FAIL {
                out get(report, 1)
              }
            }
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOK2globalFAILsemantic error at 1:1: invalid name `bad?name`FAILsemantic error at 1:1: invalid name `.hidden`FAILsemantic error at 1:1: invalid name `len`FAILsemantic error at 1:1: invalid name `bad?name`FAILsemantic error at 1:1: duplicate parameter `value`FAILsemantic error at 1:1: invalid name `bad?name`FAILsemantic error at 2:1: duplicate name `item`FAILsemantic error at 1:1: invalid name `bad?name`FAILsemantic error at 3:1: invalid secretup target `value`FAILsemantic error at 3:1: invalid self target `value`FAILsemantic error at 4:1: unknown variable `unit`"
        );
    }

    #[test]
    fn source_runtime_checker_validates_protection_flow_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr valid_assignments = "ASVInt hidden = 1 \nSASVInt vault = hidden \nVTime temporary = hidden \nASVInt copy = temporary"
            AVStr valid_tags = "List items = [1:ASV, 2:SASV] \nSASVInt vault = 1"
            AVStr valid_secret_input = "ASVStr value = secret input"
            AVStr bad_decl = "ASVInt hidden = 1 \nAVInt public = hidden"
            AVStr bad_assign = "ASVInt hidden = 1 \nAVInt public = 0 \npublic = hidden"
            AVStr bad_secret_input_av = "AVStr public = secret input"
            AVStr bad_input_sasv = "SASVStr vault = input"
            AVStr bad_secret_input_sasv = "SASVStr vault = secret input"
            AVStr bad_tag = "ASVInt hidden = 1 \nList items = [hidden:AV]"
            AVStr bad_out = "ASVInt hidden = 1 \nout hidden"
            AVStr bad_derived_out = "ASVInt hidden = 1 \nout hidden + 1"
            AVStr bad_vtime = "ASVInt hidden = 1 \nVTime temporary = hidden \nAVInt public = temporary"
            AVStr bad_list_out = "List items = [1:ASV] \nout items"
            AVStr bad_get_out = "List items = [1:ASV] \nout get(items, 0)"
            AVStr bad_self = "ASVInt hidden = 1 \nout hidden =self="
            AVStr bad_stop = "ASVInt hidden = 1 \nstop hidden"
            AVStr bad_fail = "ASVInt hidden = 1 \nfail hidden"
            AVStr bad_secretup_out = "AVInt value = 1 \nsecretup(value) \nout value"
            AVStr bad_secretup_limit = "AVInt value = 1 \nsecretup(value) \nsecretup(value) \nsecretup(value)"
            AVStr bad_add_out = "List items = [1] \nASVInt hidden = 2 \nadd(items, hidden) \nout items"
            AVStr bad_call_out = "func anys VTime echo(anys VTime value) { \nreturn value \n} \nASVInt hidden = 1 \nout echo(hidden)"
            VTime indexed_secret_report = bootstrap.run_report(bad_get_out)

            List reports = [
              bootstrap.compile_report(valid_assignments),
              bootstrap.compile_report(valid_tags),
              bootstrap.compile_report(valid_secret_input),
              bootstrap.compile_report(bad_decl),
              bootstrap.compile_report(bad_assign),
              bootstrap.compile_report(bad_secret_input_av),
              bootstrap.compile_report(bad_input_sasv),
              bootstrap.compile_report(bad_secret_input_sasv),
              bootstrap.compile_report(bad_tag),
              bootstrap.compile_report(bad_out),
              bootstrap.compile_report(bad_derived_out),
              bootstrap.compile_report(bad_vtime),
              bootstrap.compile_report(bad_list_out),
              indexed_secret_report,
              bootstrap.compile_report(bad_self),
              bootstrap.compile_report(bad_stop),
              bootstrap.compile_report(bad_fail),
              bootstrap.compile_report(bad_secretup_out),
              bootstrap.compile_report(bad_secretup_limit),
              bootstrap.compile_report(bad_add_out),
              bootstrap.compile_report(bad_call_out)
            ]

            pick(reports): report {
              out get(report, 0)

              if get(report, 0) == checker.STATUS_FAIL {
                out get(report, 1)
              }
            }
            out get(get(indexed_secret_report, 1), 0)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "OKOKOKFAILsemantic error at 2:1: protection downgrade `public`: source ASV, target AVFAILsemantic error at 3:1: protection downgrade `public`: source ASV, target AVFAILsemantic error at 1:1: secret expression denied `public`FAILsemantic error at 1:1: secret expression denied `vault`FAILsemantic error at 1:1: secret expression denied `vault`FAILsemantic error at 2:1: protection downgrade `list element`: source ASV, target AVFAILsemantic error at 2:1: secret expression denied `out`FAILsemantic error at 2:1: secret expression denied `out`FAILsemantic error at 3:1: protection downgrade `public`: source ASV, target AVFAILsemantic error at 2:1: secret expression denied `out`OKFAILsemantic error at 2:1: secret expression denied `hidden`FAILsemantic error at 2:1: secret expression denied `stop`FAILsemantic error at 2:1: secret expression denied `fail`FAILsemantic error at 3:1: secret expression denied `out`FAILsemantic error at 4:1: invalid secretup target `value`FAILsemantic error at 4:1: secret expression denied `out`FAILsemantic error at 5:1: secret expression denied `out`DENIED"
        );
    }

    #[test]
    fn source_runtime_checker_blocks_compound_vtime_laundering_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "SASVInt vault = 4 \nVTime item = vault \nitem += 1 \nVTime temporary = str(item) \nAVStr stolen = temporary \nout stolen"
            VTime report = bootstrap.compile_report(source)
            out get(report, 0)
            out get(report, 1)
            "#,
        )
        .unwrap();

        assert_eq!(
            output,
            "FAILsemantic error at 5:1: protection downgrade `stolen`: source SASV, target AV"
        );
    }

    #[test]
    fn runtime_refuses_compound_vtime_laundering_without_checker() {
        let program = apl_parser::parse_program(
            r#"
            SASVInt vault = 4
            VTime item = vault
            item += 1
            VTime temporary = str(item)
            AVStr stolen = temporary
            out stolen
            "#,
        )
        .unwrap();

        assert_eq!(
            run_program(&program, vec![]),
            Err(RuntimeError::Message(
                "refusing to downgrade declaration protection".to_owned()
            ))
        );
    }

    #[test]
    fn source_runtime_uses_apl_vm_typed_input_coercion_prelude() {
        let output = run_source_with_prelude(
            r#"
            AVStr source = "AVInt good = input \nAVInt bad = input \nAVFloat ratio = input \nAVBool flag = input \nAVStr text = input \nAVInt assigned = 0 \nassigned = input \nout good \nout bad \nout ratio \nout flag \nout text \nout assigned"
            VTime vm_output = vm.run_source_with_input(source, ["42", "oops", "2.5", "true", "abc", "7"])

            out len(vm_output)
            out get(vm_output, 0)
            out get(vm_output, 1)
            out get(vm_output, 2)
            out get(vm_output, 3)
            out get(vm_output, 4)
            out get(vm_output, 5)
            "#,
        )
        .unwrap();

        assert_eq!(output, "642NONE2.5trueabc7");
    }

    #[test]
    fn checker_keeps_split_secret_values_off_output() {
        let program = apl_parser::parse_program(
            r#"
            ASVStr source = "secret words"
            VTime parts = split(source, " ")
            out get(parts, 0)
            "#,
        )
        .unwrap();

        validate_program(&program).unwrap_err();
    }

    #[test]
    fn source_runtime_handles_loop_break_and_continue_with_jump_opcodes() {
        let output = run_source(
            r#"
            AVInt x = 0
            AVInt total = 0

            while (x < 10) (20) {
              x += 1

              if x == 2 {
                continue
              }

              if x == 5 {
                break
              }

              total += x
            }

            out total
            "#,
        )
        .unwrap();

        assert_eq!(output, "8");
    }

    #[test]
    fn compiled_program_splits_entry_and_functions() {
        let program = checked_program(
            r#"
            func anys VTime add_one(anys VTime value) {
              return value + 1
            }

            AVInt x = add_one(4)
            out x
            "#,
        );
        let compiled = compile_program(&program).unwrap();

        assert_eq!(block_ops(&compiled, compiled.entry).len(), 2);
        assert!(compiled.functions.contains_key("add_one"));
        let function_body = compiled.functions["add_one"].body;
        assert_eq!(block_ops(&compiled, function_body).len(), 1);
        assert!(matches!(
            block_ops(&compiled, function_body)[0],
            StatementOp::Return(_)
        ));
    }

    #[test]
    fn compiled_program_uses_single_linear_code_segment() {
        let program = checked_program(
            r#"
            func anys VTime add_one(anys VTime value) {
              return value + 1
            }

            AVInt x = 0
            while (x < 2) (5) {
              x = add_one(x)
            }
            out x
            "#,
        );
        let compiled = compile_program(&program).unwrap();

        assert!(!compiled.code.is_empty());
        for block in &compiled.blocks {
            assert!(block.start <= block.end);
            assert!(block.end <= compiled.code.len());
        }
        assert!(compiled
            .blocks
            .windows(2)
            .all(|pair| pair[0].end <= pair[1].start));
    }

    #[test]
    fn compiled_while_uses_loop_jump_opcodes() {
        let program = checked_program(
            r#"
            AVInt x = 0
            while (x < 3) (10) {
              x += 1
            }
            out x
            "#,
        );
        let compiled = compile_program(&program).unwrap();
        let entry_start = compiled.blocks[compiled.entry].start;
        let entry_ops = block_ops(&compiled, compiled.entry);

        assert!(matches!(entry_ops[1], StatementOp::LoopCheck { .. }));
        assert!(matches!(entry_ops[2], StatementOp::ExecLoopBody { .. }));
        assert!(matches!(
            entry_ops[3],
            StatementOp::Jump { target_pc } if target_pc == entry_start + 1
        ));
        let StatementOp::LoopCheck { normal_exit_pc, .. } = entry_ops[1] else {
            unreachable!();
        };
        assert_eq!(normal_exit_pc, entry_start + 4);
        let StatementOp::ExecLoopBody {
            body,
            continue_pc,
            break_pc,
        } = entry_ops[2]
        else {
            unreachable!();
        };
        assert_eq!(continue_pc, entry_start + 1);
        assert_eq!(break_pc, entry_start + 4);
        assert_ne!(body, compiled.entry);
        assert!(matches!(
            block_ops(&compiled, body)[0],
            StatementOp::Assignment(_)
        ));
    }

    #[test]
    fn block_frame_advances_with_program_counter() {
        let program = checked_program(
            r#"
            AVInt x = 1
            out x
            "#,
        );
        let compiled = compile_program(&program).unwrap();
        let runtime = Runtime::new(vec![]);
        let mut frame = BlockFrame {
            block_id: compiled.entry,
            pc: compiled.blocks[compiled.entry].start,
            loop_iterations: HashMap::new(),
            loop_limits: HashMap::new(),
        };
        let mut runtime = runtime;
        runtime.program = Some(ProgramHandle::Borrowed(&compiled));

        assert!(matches!(
            runtime.next_statement_op(&mut frame).unwrap(),
            Some((_, StatementOp::VariableDecl(_)))
        ));
        assert_eq!(frame.pc, compiled.blocks[compiled.entry].start + 1);
        assert!(matches!(
            runtime.next_statement_op(&mut frame).unwrap(),
            Some((_, StatementOp::Out(_)))
        ));
        assert_eq!(frame.pc, compiled.blocks[compiled.entry].start + 2);
        assert_eq!(runtime.next_statement_op(&mut frame).unwrap(), None);
    }

    #[test]
    fn compiled_if_uses_jump_opcodes() {
        let program = checked_program(
            r#"
            AVBool flag = false
            if flag == true {
              out "yes"
            } else {
              out "no"
            }
            "#,
        );
        let compiled = compile_program(&program).unwrap();
        let entry_ops = block_ops(&compiled, compiled.entry);

        assert!(matches!(entry_ops[1], StatementOp::JumpIfFalse { .. }));
        assert!(matches!(entry_ops[2], StatementOp::ExecScopedBlock(_)));
        assert!(matches!(entry_ops[3], StatementOp::Jump { .. }));
        assert!(matches!(entry_ops[4], StatementOp::ExecScopedBlock(_)));

        let StatementOp::JumpIfFalse { target_pc, .. } = entry_ops[1] else {
            unreachable!();
        };
        assert_eq!(target_pc, compiled.blocks[compiled.entry].start + 4);
        let StatementOp::Jump { target_pc } = entry_ops[3] else {
            unreachable!();
        };
        assert_eq!(target_pc, compiled.blocks[compiled.entry].start + 5);
    }

    #[test]
    fn compiled_expressions_are_stack_opcodes() {
        let program = checked_program("AVInt value = (2 + 3) * 4");
        let compiled = compile_program(&program).unwrap();

        let StatementOp::VariableDecl(decl) = &block_ops(&compiled, compiled.entry)[0] else {
            panic!("expected variable declaration");
        };

        assert_eq!(
            decl.initial_value.ops,
            vec![
                ExpressionOp::PushLiteral(Value::Int(2)),
                ExpressionOp::PushLiteral(Value::Int(3)),
                ExpressionOp::Binary(BinaryOperator::Add),
                ExpressionOp::PushLiteral(Value::Int(4)),
                ExpressionOp::Binary(BinaryOperator::Mul),
            ]
        );
    }

    #[test]
    fn runs_compiled_ir_bytes() {
        let program = checked_program(
            r#"
            func anys VTime add_one(anys VTime value) {
              return value + 1
            }

            AVInt x = add_one(4)
            out x
            "#,
        );
        let ir = apl_ir::encode_program(&program).unwrap();
        let compiled = compile_ir_bytes(&ir).unwrap();
        let output = run_compiled_program(&compiled, vec![]).unwrap();

        assert_eq!(output.stdout, "5");
    }

    #[test]
    fn source_runtime_keeps_nested_secret_list_values_off_output() {
        let program = apl_parser::parse_program(
            r#"
            List outer = [[1:SASV], "public"]
            out outer
            "#,
        )
        .unwrap();
        validate_program(&program).unwrap_err();
    }

    #[test]
    fn mixed_secret_list_allows_public_indexed_element() {
        let source = r#"List data = [100, "public", "password":ASV, 42:SASV]
out data[0]"#;
        assert_eq!(run_source(source).unwrap(), "100");
    }

    #[test]
    fn mixed_secret_list_rejects_secret_indexed_element() {
        let source = r#"List data = [100, "public", "password":ASV, 42:SASV]
out data[2]"#;
        assert_eq!(
            run_source(source),
            Err(RuntimeError::Message("refusing to output secret value".to_owned()))
        );
    }

    #[test]
    fn mixed_secret_list_get_allows_public_indexed_element() {
        let source = r#"List data = [100, "public", "password":ASV, 42:SASV]
out std::get(data, 0)"#;
        assert_eq!(run_source(source).unwrap(), "100");
    }

    #[test]
    fn encode_decodes_utf8_bytes_and_keeps_other_conversions() {
        assert_eq!(run_source("out encode(\"Str\", bytes(\"APL\"))").unwrap(), "APL");
        assert_eq!(run_source("out encode(\"Bytes\", \"APL\")").unwrap(), "[65, 80, 76]");
        assert_eq!(run_source("out typeof(encode(\"Bytes\", [65, 80, 76]))").unwrap(), "Bytes");
        assert_eq!(run_source("out encode(\"Int\", \"42\")").unwrap(), "42");
    }

    #[test]
    fn runtime_keeps_dynamically_added_secret_list_values_off_output() {
        let program = Program::new(vec![
            Statement::ListDecl(ListDecl {
                name: "items".to_owned(),
                elements: vec![],
            }),
            Statement::AddToList {
                list_name: "items".to_owned(),
                element: ListElement {
                    value: Expression::Literal(Value::Str("hidden".to_owned())),
                    protection: Some(ProtectionLevel::Asv),
                },
            },
            Statement::Out(Expression::Variable("items".to_owned())),
        ]);

        assert_eq!(
            run_program(&program, vec![]),
            Err(RuntimeError::Message(
                "refusing to output secret value".to_owned()
            ))
        );
    }

    #[test]
    fn runtime_keeps_dynamically_replaced_secret_list_values_off_output() {
        let program = Program::new(vec![
            Statement::ListDecl(ListDecl {
                name: "items".to_owned(),
                elements: vec![ListElement {
                    value: Expression::Literal(Value::Int(1)),
                    protection: None,
                }],
            }),
            Statement::SetListElement {
                list_name: "items".to_owned(),
                index: Expression::Literal(Value::Int(0)),
                element: ListElement {
                    value: Expression::Literal(Value::Str("hidden".to_owned())),
                    protection: Some(ProtectionLevel::Sasv),
                },
            },
            Statement::Out(Expression::Variable("items".to_owned())),
        ]);

        assert_eq!(
            run_program(&program, vec![]),
            Err(RuntimeError::Message(
                "refusing to output secret value".to_owned()
            ))
        );
    }

    #[test]
    fn negative_index_too_far_returns_none() {
        let output = run_source(
            r#"
            List items = ["a", "b"]
            VTime item = items[-3]
            out item
            "#,
        )
        .unwrap();

        assert_eq!(output, "NONE");
    }

    #[test]
    fn stop_inside_function_stops_program() {
        let output = run_source(
            r#"
            func anys VTime halt() {
              stop "done"
            }

            VTime unused = halt()
            out "after"
            "#,
        )
        .unwrap();

        assert_eq!(output, "done\n");
    }
}
