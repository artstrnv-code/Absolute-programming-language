//! Cooperative station admission for APL virtual trains.
//!
//! A queued train has no native thread waiting for it. The host keeps its
//! continuation and calls `admit_next` when it can run more work. This module
//! owns scheduling state; parsing, value protection, and continuation lowering
//! belong to the compiler and runtime layers.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Condvar, Mutex};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StationId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrainId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainState {
    Queued(StationId),
    Admitted(StationId),
    WaitingFor { target: TrainId, station: StationId },
    Finished,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleError {
    GraphSealed,
    UnknownStation,
    UnknownTrain,
    NotAdmitted,
    StationOccupied,
    NoConnection { from: StationId, to: StationId },
    InvalidWorkerCount,
    ContinuationPanicked,
    GuardFailed { train: TrainId, reason: String },
    GuardPanicked { train: TrainId },
    ContinuationFailed { train: TrainId, reason: String },
    NotCancelled,
    BaggageAlreadyRecovered,
    NotFinished,
    RecoveryFailed { train: TrainId, target: TrainId, reason: String },
    RecoveryPanicked { train: TrainId, target: TrainId },
    JoinSelf,
    JoinCycle { train: TrainId, target: TrainId },
    UnknownTrainHandle(i64),
    DuplicateTrainHandle(i64),
}

/// A station field or a train's private cargo field. `Some(Vec::new())` is an
/// occupied list value; only `None` is an empty typed slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot<V> {
    value: Option<V>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    EmptySource,
    OccupiedDestination,
    RejectedValue,
}

impl<V> Slot<V> {
    pub fn empty() -> Self {
        Self { value: None }
    }

    pub fn occupied(value: V) -> Self {
        Self { value: Some(value) }
    }

    pub fn get(&self) -> Option<&V> {
        self.value.as_ref()
    }

    /// `accept` checks the destination's type and secrecy contract. All
    /// checks precede the move, so failure leaves both owners untouched.
    pub fn move_from(
        &mut self,
        source: &mut Self,
        accept: impl FnOnce(&V) -> bool,
    ) -> Result<(), TransferError> {
        if self.value.is_some() {
            return Err(TransferError::OccupiedDestination);
        }
        let value = source.value.as_ref().ok_or(TransferError::EmptySource)?;
        if !accept(value) {
            return Err(TransferError::RejectedValue);
        }
        self.value = source.value.take();
        Ok(())
    }
}

/// A guard must depend only on the requesting train's baggage and the
/// destination station's state. False results are cached until that station
/// changes; closures observing external mutable state violate this contract.
pub type Guard<S, T> = Box<dyn Fn(&T, &S) -> Result<bool, String> + Send + Sync>;

struct Station<S> {
    state: Option<S>,
    generation: u64,
    blocked_generation: Option<u64>,
    outgoing: Vec<StationId>,
    occupant: Option<TrainId>,
    queue: VecDeque<TrainId>,
}

struct Train<S, T> {
    baggage: Option<T>,
    state: TrainState,
    guard: Option<Guard<S, T>>,
    false_guard_generation: Option<u64>,
}

/// Owns a fixed graph and its virtual trains. `admit_next` never waits: an
/// ineligible train remains queued while the caller can run another train.
pub struct Scheduler<S, T> {
    stations: Vec<Station<S>>,
    trains: Vec<Train<S, T>>,
    sealed: bool,
    next_station: usize,
}

impl<S, T> Default for Scheduler<S, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S, T> Scheduler<S, T> {
    pub fn new() -> Self {
        Self {
            stations: Vec::new(),
            trains: Vec::new(),
            sealed: false,
            next_station: 0,
        }
    }

    pub fn add_station(&mut self, state: S) -> Result<StationId, ScheduleError> {
        if self.sealed {
            return Err(ScheduleError::GraphSealed);
        }
        let id = StationId(self.stations.len());
        self.stations.push(Station {
            state: Some(state),
            generation: 0,
            blocked_generation: None,
            outgoing: Vec::new(),
            occupant: None,
            queue: VecDeque::new(),
        });
        Ok(id)
    }

    pub fn connect(&mut self, from: StationId, to: StationId) -> Result<(), ScheduleError> {
        if self.sealed {
            return Err(ScheduleError::GraphSealed);
        }
        self.require_station(to)?;
        let station = self
            .stations
            .get_mut(from.0)
            .ok_or(ScheduleError::UnknownStation)?;
        if !station.outgoing.contains(&to) {
            station.outgoing.push(to);
        }
        Ok(())
    }

    /// Spawning seals the graph. The train queues at its start station but
    /// does not occupy it until `admit_next` succeeds.
    pub fn spawn(
        &mut self,
        start: StationId,
        baggage: T,
        guard: Option<Guard<S, T>>,
    ) -> Result<TrainId, ScheduleError> {
        self.require_station(start)?;
        self.sealed = true;
        let id = TrainId(self.trains.len());
        self.trains.push(Train {
            baggage: Some(baggage),
            state: TrainState::Queued(start),
            guard,
            false_guard_generation: None,
        });
        self.stations[start.0].queue.push_back(id);
        self.stations[start.0].blocked_generation = None;
        Ok(id)
    }

    /// Admits an eligible queued train at a free station. The search skips
    /// false guards, preserving FIFO among eligible trains from each edge.
    /// Free stations are scanned round-robin so one busy route cannot stop
    /// unrelated work.
    pub fn admit_next(&mut self) -> Result<Option<(TrainId, StationId)>, ScheduleError> {
        let count = self.stations.len();
        for offset in 0..count {
            let station_id = StationId((self.next_station + offset) % count);
            let station = &self.stations[station_id.0];
            if station.occupant.is_some() {
                continue;
            }
            if station.blocked_generation == Some(station.generation) {
                continue;
            }
            let mut candidate = None;
            let mut failure = None;
            for (position, train_id) in station.queue.iter().copied().enumerate() {
                let train = &self.trains[train_id.0];
                if train.guard.is_some()
                    && train.false_guard_generation == Some(station.generation) {
                    continue;
                }
                let outcome = train.guard.as_ref().map_or(Ok(Ok(true)), |guard| {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        guard(
                            train.baggage.as_ref().expect("queued train has baggage"),
                            station.state.as_ref().expect("free station has state"),
                        )
                    }))
                });
                match outcome {
                    Ok(Ok(true)) => {
                        candidate = Some(position);
                        break;
                    }
                    Ok(Ok(false)) => {
                        self.trains[train_id.0].false_guard_generation = Some(station.generation);
                    }
                    Ok(Err(reason)) => {
                        failure = Some(ScheduleError::GuardFailed {
                            train: train_id,
                            reason,
                        });
                        break;
                    }
                    Err(_) => {
                        failure = Some(ScheduleError::GuardPanicked { train: train_id });
                        break;
                    }
                }
            }
            if let Some(error) = failure {
                let train_id = match &error {
                    ScheduleError::GuardFailed { train, .. }
                    | ScheduleError::GuardPanicked { train } => *train,
                    _ => unreachable!(),
                };
                self.cancel(train_id)?;
                return Err(error);
            }
            let Some(position) = candidate else {
                self.stations[station_id.0].blocked_generation = Some(station.generation);
                continue;
            };
            let train_id = self.stations[station_id.0]
                .queue
                .remove(position)
                .expect("candidate was in station queue");
            self.stations[station_id.0].occupant = Some(train_id);
            self.trains[train_id.0].state = TrainState::Admitted(station_id);
            self.trains[train_id.0].guard = None;
            self.trains[train_id.0].false_guard_generation = None;
            self.next_station = (station_id.0 + 1) % count;
            return Ok(Some((train_id, station_id)));
        }
        Ok(None)
    }

    /// Runs one piece of station work with exclusive access to the station's
    /// state and this train's private baggage.
    pub fn with_admitted<R>(
        &mut self,
        train_id: TrainId,
        work: impl FnOnce(&mut T, &mut S) -> R,
    ) -> Result<R, ScheduleError> {
        let station_id = self.admitted_station(train_id)?;
        let train = &mut self.trains[train_id.0];
        let station = &mut self.stations[station_id.0];
        Ok(work(
            train.baggage.as_mut().expect("admitted train has baggage"),
            station.state.as_mut().expect("occupied station has state"),
        ))
    }

    /// Operates on a cancelled train's retained baggage while the caller owns
    /// its current station. The callback must validate before moving a value.
    pub fn with_cancelled_baggage_at_admitted<R>(
        &mut self,
        target: TrainId,
        caller: TrainId,
        work: impl FnOnce(&mut T, &mut S) -> R,
    ) -> Result<R, ScheduleError> {
        if self.train_state(target)? != TrainState::Cancelled {
            return Err(ScheduleError::NotCancelled);
        }
        let station_id = self.admitted_station(caller)?;
        let baggage = self.trains[target.0].baggage.as_mut()
            .ok_or(ScheduleError::BaggageAlreadyRecovered)?;
        let station = self.stations[station_id.0].state.as_mut()
            .expect("admitted station has state");
        Ok(work(baggage, station))
    }

    /// Applies a host event to a free station. This can make a parked guard
    /// eligible without reserving a worker for the waiting train.
    pub fn with_free_station<R>(
        &mut self,
        station_id: StationId,
        update: impl FnOnce(&mut S) -> R,
    ) -> Result<R, ScheduleError> {
        let station = self
            .stations
            .get_mut(station_id.0)
            .ok_or(ScheduleError::UnknownStation)?;
        if station.occupant.is_some() {
            return Err(ScheduleError::StationOccupied);
        }
        let result = update(station.state.as_mut().expect("free station has state"));
        station.generation = station.generation.wrapping_add(1);
        Ok(result)
    }

    /// Releases the current station before queuing at the next one. A failed
    /// route check leaves the train admitted at its original station.
    pub fn move_to(
        &mut self,
        train_id: TrainId,
        destination: StationId,
        guard: Option<Guard<S, T>>,
    ) -> Result<(), ScheduleError> {
        let from = self.admitted_station(train_id)?;
        self.require_station(destination)?;
        if !self.stations[from.0].outgoing.contains(&destination) {
            return Err(ScheduleError::NoConnection {
                from,
                to: destination,
            });
        }
        self.stations[from.0].occupant = None;
        self.stations[from.0].generation = self.stations[from.0].generation.wrapping_add(1);
        let train = &mut self.trains[train_id.0];
        train.state = TrainState::Queued(destination);
        train.guard = guard;
        train.false_guard_generation = None;
        self.stations[destination.0].queue.push_back(train_id);
        self.stations[destination.0].blocked_generation = None;
        Ok(())
    }

    pub fn finish(&mut self, train_id: TrainId) -> Result<(), ScheduleError> {
        let station_id = self.admitted_station(train_id)?;
        self.stations[station_id.0].occupant = None;
        self.stations[station_id.0].generation = self.stations[station_id.0].generation.wrapping_add(1);
        self.trains[train_id.0].state = TrainState::Finished;
        self.wake_joiners(train_id);
        Ok(())
    }

    /// Releases the station while this train waits for another to terminate.
    /// Neither the station nor a native worker is held by the waiter.
    pub fn join(&mut self, train_id: TrainId, target: TrainId) -> Result<(), ScheduleError> {
        let station_id = self.admitted_station(train_id)?;
        self.train_state(target)?;
        if train_id == target {
            return Err(ScheduleError::JoinSelf);
        }
        let mut dependency = target;
        while let TrainState::WaitingFor { target: next, .. } = self.trains[dependency.0].state {
            if next == train_id {
                return Err(ScheduleError::JoinCycle { train: train_id, target });
            }
            dependency = next;
        }
        self.stations[station_id.0].occupant = None;
        self.stations[station_id.0].generation = self.stations[station_id.0].generation.wrapping_add(1);
        if matches!(self.trains[target.0].state, TrainState::Finished | TrainState::Cancelled) {
            self.trains[train_id.0].state = TrainState::Queued(station_id);
            self.stations[station_id.0].queue.push_back(train_id);
            self.stations[station_id.0].blocked_generation = None;
        } else {
            self.trains[train_id.0].state = TrainState::WaitingFor { target, station: station_id };
        }
        Ok(())
    }

    /// Yields the worker after an atomic station action. This is a continuation
    /// of the current admission, so it is placed ahead of new arrivals.
    pub fn requeue_current(&mut self, train_id: TrainId) -> Result<(), ScheduleError> {
        let station_id = self.admitted_station(train_id)?;
        self.stations[station_id.0].occupant = None;
        self.stations[station_id.0].generation = self.stations[station_id.0].generation.wrapping_add(1);
        self.trains[train_id.0].state = TrainState::Queued(station_id);
        self.stations[station_id.0].queue.push_front(train_id);
        self.stations[station_id.0].blocked_generation = None;
        Ok(())
    }

    fn wake_joiners(&mut self, target: TrainId) {
        for index in 0..self.trains.len() {
            let TrainState::WaitingFor { target: awaited, station } = self.trains[index].state else {
                continue;
            };
            if awaited == target {
                self.trains[index].state = TrainState::Queued(station);
                self.stations[station.0].queue.push_back(TrainId(index));
                self.stations[station.0].blocked_generation = None;
            }
        }
    }

    /// Cancellation releases an occupied station or removes a parked train.
    pub fn cancel(&mut self, train_id: TrainId) -> Result<(), ScheduleError> {
        let state = self.train_state(train_id)?;
        match state {
            TrainState::Admitted(station_id) => {
                self.stations[station_id.0].occupant = None;
                self.stations[station_id.0].generation = self.stations[station_id.0].generation.wrapping_add(1);
            }
            TrainState::Queued(station_id) => self.stations[station_id.0]
                .queue
                .retain(|candidate| *candidate != train_id),
            TrainState::WaitingFor { .. } => {},
            TrainState::Finished | TrainState::Cancelled => return Ok(()),
        }
        self.trains[train_id.0].guard = None;
        self.trains[train_id.0].false_guard_generation = None;
        self.trains[train_id.0].state = TrainState::Cancelled;
        self.wake_joiners(train_id);
        Ok(())
    }

    pub fn train_state(&self, train_id: TrainId) -> Result<TrainState, ScheduleError> {
        self.trains
            .get(train_id.0)
            .map(|train| train.state)
            .ok_or(ScheduleError::UnknownTrain)
    }

    /// Hands a cancelled train's private state to the host error handler.
    /// A successful recovery consumes it, so ownership cannot be duplicated.
    pub fn recover_cancelled_baggage(
        &mut self,
        train_id: TrainId,
    ) -> Result<Option<T>, ScheduleError> {
        if self.train_state(train_id)? != TrainState::Cancelled {
            return Err(ScheduleError::NotCancelled);
        }
        Ok(self.trains[train_id.0].baggage.take())
    }

    pub fn take_finished_baggage(&mut self, train_id: TrainId) -> Result<Option<T>, ScheduleError> {
        if self.train_state(train_id)? != TrainState::Finished {
            return Err(ScheduleError::NotFinished);
        }
        Ok(self.trains[train_id.0].baggage.take())
    }

    pub fn has_live_trains(&self) -> bool {
        self.trains
            .iter()
            .any(|train| matches!(train.state, TrainState::Queued(_) | TrainState::Admitted(_)
                | TrainState::WaitingFor { .. }))
    }

    fn admitted_station(&self, train_id: TrainId) -> Result<StationId, ScheduleError> {
        match self.train_state(train_id)? {
            TrainState::Admitted(station_id) => Ok(station_id),
            _ => Err(ScheduleError::NotAdmitted),
        }
    }

    fn require_station(&self, station_id: StationId) -> Result<(), ScheduleError> {
        self.stations
            .get(station_id.0)
            .map(|_| ())
            .ok_or(ScheduleError::UnknownStation)
    }

    /// Temporarily gives a worker sole ownership of the admitted train and
    /// station. The scheduler lock can then be released while work runs.
    fn take_admitted(&mut self, train_id: TrainId) -> (StationId, T, S) {
        let station_id = self.admitted_station(train_id).expect("train was admitted");
        let baggage = self.trains[train_id.0]
            .baggage
            .take()
            .expect("admitted train has baggage");
        let state = self.stations[station_id.0]
            .state
            .take()
            .expect("occupied station has state");
        (station_id, baggage, state)
    }

    fn restore_admitted(&mut self, train_id: TrainId, station_id: StationId, baggage: T, state: S) {
        debug_assert_eq!(
            self.trains[train_id.0].state,
            TrainState::Admitted(station_id)
        );
        debug_assert!(self.trains[train_id.0].baggage.is_none());
        debug_assert!(self.stations[station_id.0].state.is_none());
        self.trains[train_id.0].baggage = Some(baggage);
        self.stations[station_id.0].state = Some(state);
    }
}

/// The result of resuming a train's saved continuation once. Compiled APL
/// station bodies will produce one of these at each suspension point.
pub enum TrainStep<S, T> {
    Move {
        destination: StationId,
        guard: Option<Guard<S, T>>,
    },
    /// Enqueue a new virtual train, then apply the parent's next scheduling
    /// action. A guarded child may park immediately without holding a worker.
    Spawn {
        start: StationId,
        baggage: T,
        guard: Option<Guard<S, T>>,
        label: Option<String>,
        handle: Option<i64>,
        continuation: Continuation<S, T>,
        then: Box<TrainStep<S, T>>,
    },
    /// Park until another train finishes or is cancelled, then requeue at the
    /// current station. The continuation can inspect the target's final state.
    Join { target: TrainId },
    /// A public APL handle assigned when `threads::spawn` was evaluated.
    JoinHandle {
        target: i64,
        on_resume: Box<dyn FnOnce(&mut T, TrainState) + Send>,
    },
    /// Request cancellation of a spawned instance without blocking the caller.
    CancelHandle { target: i64, then: Box<TrainStep<S, T>> },
    /// Move one safe slot from a cancelled train into the caller's station,
    /// then resume the caller after station admission.
    RecoverHandle {
        target: i64,
        operation: Box<dyn FnOnce(&mut T, &mut S) -> Result<(), String> + Send>,
    },
    Finish,
    Fail(String),
}

pub type Continuation<S, T> = Box<dyn FnMut(&mut T, &mut S) -> TrainStep<S, T> + Send>;

struct WorkUnit<S, T> {
    train_id: TrainId,
    station_id: StationId,
    baggage: T,
    station: S,
    continuation: Continuation<S, T>,
}

impl<S, T> WorkUnit<S, T> {
    fn resume(&mut self) -> TrainStep<S, T> {
        (self.continuation)(&mut self.baggage, &mut self.station)
    }
}

/// A cooperative execution loop. A continuation is stored separately from a
/// native worker; when admission fails, `run_one` returns immediately and all
/// queued continuations remain available for a later call.
pub struct Engine<S, T> {
    scheduler: Scheduler<S, T>,
    continuations: Vec<Option<Continuation<S, T>>>,
    spawned: Vec<(TrainId, Option<String>)>,
    handles: HashMap<i64, TrainId>,
    pending_cancels: HashSet<TrainId>,
    join_completions: HashMap<TrainId, (TrainId, Box<dyn FnOnce(&mut T, TrainState) + Send>)>,
}

impl<S, T> Default for Engine<S, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S, T> Engine<S, T> {
    pub fn new() -> Self {
        Self {
            scheduler: Scheduler::new(),
            continuations: Vec::new(),
            spawned: Vec::new(),
            handles: HashMap::new(),
            pending_cancels: HashSet::new(),
            join_completions: HashMap::new(),
        }
    }

    pub fn drain_spawned(&mut self) -> Vec<(TrainId, Option<String>)> {
        std::mem::take(&mut self.spawned)
    }

    /// Resolves the public ID returned by APL `threads::spawn` to this
    /// scheduler's internal train ID. Handles from other sessions are absent.
    pub fn train_id_for_handle(&self, handle: i64) -> Option<TrainId> {
        self.handles.get(&handle).copied()
    }

    pub fn scheduler(&self) -> &Scheduler<S, T> {
        &self.scheduler
    }

    pub fn recover_cancelled_baggage(
        &mut self,
        train_id: TrainId,
    ) -> Result<Option<T>, ScheduleError> {
        self.scheduler.recover_cancelled_baggage(train_id)
    }

    /// Cancels a queued train between worker-pool runs. Its baggage remains
    /// available through `recover_cancelled_baggage` exactly once.
    pub fn cancel(&mut self, train_id: TrainId) -> Result<(), ScheduleError> {
        self.scheduler.cancel(train_id)?;
        self.continuations[train_id.0] = None;
        self.pending_cancels.remove(&train_id);
        self.join_completions.remove(&train_id);
        Ok(())
    }

    pub fn take_finished_baggage(&mut self, train_id: TrainId) -> Result<Option<T>, ScheduleError> {
        self.scheduler.take_finished_baggage(train_id)
    }

    pub fn add_station(&mut self, state: S) -> Result<StationId, ScheduleError> {
        self.scheduler.add_station(state)
    }

    pub fn connect(&mut self, from: StationId, to: StationId) -> Result<(), ScheduleError> {
        self.scheduler.connect(from, to)
    }

    pub fn with_free_station<R>(
        &mut self,
        station_id: StationId,
        update: impl FnOnce(&mut S) -> R,
    ) -> Result<R, ScheduleError> {
        self.scheduler.with_free_station(station_id, update)
    }

    pub fn spawn(
        &mut self,
        start: StationId,
        baggage: T,
        guard: Option<Guard<S, T>>,
        continuation: impl FnMut(&mut T, &mut S) -> TrainStep<S, T> + Send + 'static,
    ) -> Result<TrainId, ScheduleError> {
        let id = self.scheduler.spawn(start, baggage, guard)?;
        debug_assert_eq!(id.0, self.continuations.len());
        self.continuations.push(Some(Box::new(continuation)));
        Ok(id)
    }

    pub fn run_one(&mut self) -> Result<Option<TrainId>, ScheduleError> {
        let Some(mut work) = self.dispatch_next()? else {
            return Ok(None);
        };
        let train_id = work.train_id;
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work.resume()));
        match outcome {
            Ok(step) => self.complete(work, step)?,
            Err(_) => {
                self.cancel_in_flight(work)?;
                return Err(ScheduleError::ContinuationPanicked);
            }
        }
        Ok(Some(train_id))
    }

    fn dispatch_next(&mut self) -> Result<Option<WorkUnit<S, T>>, ScheduleError> {
        let Some((train_id, _)) = self.scheduler.admit_next()? else {
            return Ok(None);
        };
        let (station_id, mut baggage, station) = self.scheduler.take_admitted(train_id);
        if let Some((target, on_resume)) = self.join_completions.remove(&train_id) {
            let status = self.scheduler.train_state(target)?;
            debug_assert!(matches!(status, TrainState::Finished | TrainState::Cancelled));
            on_resume(&mut baggage, status);
        }
        let continuation = self.continuations[train_id.0]
            .take()
            .expect("admitted train has continuation");
        Ok(Some(WorkUnit {
            train_id,
            station_id,
            baggage,
            station,
            continuation,
        }))
    }

    fn complete(
        &mut self,
        work: WorkUnit<S, T>,
        step: TrainStep<S, T>,
    ) -> Result<(), ScheduleError> {
        let WorkUnit {
            train_id,
            station_id,
            baggage,
            station,
            continuation,
        } = work;
        self.scheduler
            .restore_admitted(train_id, station_id, baggage, station);
        self.continuations[train_id.0] = Some(continuation);
        if self.pending_cancels.remove(&train_id) {
            return self.cancel(train_id);
        }
        let result = self.apply_step(train_id, step);
        if result.is_err() {
            // A malformed route must not leave the station permanently held.
            self.scheduler.cancel(train_id)?;
        }
        result?;
        Ok(())
    }

    fn apply_step(&mut self, train_id: TrainId, mut step: TrainStep<S, T>) -> Result<(), ScheduleError> {
        loop {
            match step {
                TrainStep::Move { destination, guard } => {
                    return self.scheduler.move_to(train_id, destination, guard);
                }
                TrainStep::Spawn { start, baggage, guard, label, handle, continuation, then } => {
                    if let Some(handle) = handle {
                        if self.handles.contains_key(&handle) {
                            return Err(ScheduleError::DuplicateTrainHandle(handle));
                        }
                    }
                    let child = self.scheduler.spawn(start, baggage, guard)?;
                    debug_assert_eq!(child.0, self.continuations.len());
                    self.continuations.push(Some(continuation));
                    self.spawned.push((child, label));
                    if let Some(handle) = handle {
                        self.handles.insert(handle, child);
                    }
                    step = *then;
                }
                TrainStep::Join { target } => return self.scheduler.join(train_id, target),
                TrainStep::JoinHandle { target, on_resume } => {
                    let child = *self.handles.get(&target)
                        .ok_or(ScheduleError::UnknownTrainHandle(target))?;
                    self.scheduler.join(train_id, child)?;
                    self.join_completions.insert(train_id, (child, on_resume));
                    return Ok(());
                }
                TrainStep::CancelHandle { target, then } => {
                    let child = *self.handles.get(&target)
                        .ok_or(ScheduleError::UnknownTrainHandle(target))?;
                    let in_flight = matches!(self.scheduler.train_state(child)?, TrainState::Admitted(_))
                        && self.continuations[child.0].is_none();
                    if in_flight {
                        self.pending_cancels.insert(child);
                    } else {
                        self.cancel(child)?;
                    }
                    if child == train_id {
                        return Ok(());
                    }
                    step = *then;
                }
                TrainStep::RecoverHandle { target, operation } => {
                    let child = *self.handles.get(&target)
                        .ok_or(ScheduleError::UnknownTrainHandle(target))?;
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||
                        self.scheduler.with_cancelled_baggage_at_admitted(child, train_id, operation)
                    )).map_err(|_| ScheduleError::RecoveryPanicked { train: train_id, target: child })??;
                    result
                        .map_err(|reason| ScheduleError::RecoveryFailed { train: train_id, target: child, reason })?;
                    return self.scheduler.requeue_current(train_id);
                }
                TrainStep::Finish => return self.scheduler.finish(train_id),
                TrainStep::Fail(reason) => {
                    self.scheduler.cancel(train_id)?;
                    return Err(ScheduleError::ContinuationFailed { train: train_id, reason });
                }
            }
        }
    }

    fn cancel_in_flight(&mut self, work: WorkUnit<S, T>) -> Result<(), ScheduleError> {
        let WorkUnit {
            train_id,
            station_id,
            baggage,
            station,
            continuation,
        } = work;
        self.scheduler
            .restore_admitted(train_id, station_id, baggage, station);
        self.continuations[train_id.0] = Some(continuation);
        self.pending_cancels.remove(&train_id);
        self.join_completions.remove(&train_id);
        self.scheduler.cancel(train_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolRun {
    Completed,
    Parked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolRunReport {
    pub status: PoolRun,
    pub errors: Vec<ScheduleError>,
}

struct PoolState<S, T> {
    engine: Engine<S, T>,
    active: usize,
    errors: Vec<ScheduleError>,
}

impl<S: Send, T: Send> Engine<S, T> {
    /// Runs ready trains on a bounded native worker pool. Workers take a train
    /// and its station state out of the scheduler, release the scheduler lock,
    /// and execute independently. A train queued behind a false guard consumes
    /// no worker. `Parked` means live trains remain but none can currently run;
    /// a later external event can call this method again after updating state.
    pub fn run_workers(&mut self, worker_count: usize) -> Result<PoolRun, ScheduleError> {
        let report = self.run_workers_report(worker_count)?;
        if let Some(error) = report.errors.into_iter().next() {
            return Err(error);
        }
        Ok(report.status)
    }

    /// Drains runnable trains even when another train fails. All failures are
    /// reported with their train IDs; their private baggage remains recoverable.
    pub fn run_workers_report(&mut self, worker_count: usize) -> Result<PoolRunReport, ScheduleError> {
        if worker_count == 0 {
            return Err(ScheduleError::InvalidWorkerCount);
        }
        let cpu_limit = thread::available_parallelism()
            .map(|count| count.get().saturating_mul(2).max(2))
            .unwrap_or(2);
        let worker_count = worker_count
            .min(self.scheduler.stations.len().max(1))
            .min(cpu_limit);
        let shared = (
            Mutex::new(PoolState {
                engine: std::mem::take(self),
                active: 0,
                errors: Vec::new(),
            }),
            Condvar::new(),
        );
        thread::scope(|scope| {
            for _ in 0..worker_count {
                scope.spawn(|| pool_worker(&shared));
            }
        });
        let state = shared
            .0
            .into_inner()
            .expect("worker released scheduler lock");
        *self = state.engine;
        Ok(PoolRunReport {
            status: if self.scheduler.has_live_trains() { PoolRun::Parked } else { PoolRun::Completed },
            errors: state.errors,
        })
    }
}

fn pool_worker<S: Send, T: Send>(shared: &(Mutex<PoolState<S, T>>, Condvar)) {
    loop {
        let mut state = shared.0.lock().expect("scheduler lock is available");
        let mut work = loop {
            match state.engine.dispatch_next() {
                Ok(Some(work)) => {
                    state.active += 1;
                    break work;
                }
                Ok(None) => {}
                Err(error) => {
                    state.errors.push(error);
                    shared.1.notify_all();
                    continue;
                }
            }
            if state.active == 0 {
                return;
            }
            state = shared.1.wait(state).expect("scheduler lock is available");
        };
        drop(state);

        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work.resume()));

        let mut state = shared.0.lock().expect("scheduler lock is available");
        let result = match outcome {
            Ok(step) => state.engine.complete(work, step),
            Err(_) => state
                .engine
                .cancel_in_flight(work)
                .and(Err(ScheduleError::ContinuationPanicked)),
        };
        state.active -= 1;
        if let Err(error) = result {
            state.errors.push(error);
        }
        shared.1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    };
    use std::time::{Duration, Instant};

    #[derive(Default)]
    struct Inbox {
        message: Option<String>,
    }

    #[test]
    fn parked_consumer_does_not_block_producer_or_worker() {
        let mut scheduler = Scheduler::<Inbox, Option<String>>::new();
        let depot = scheduler.add_station(Inbox::default()).unwrap();
        let inbox = scheduler.add_station(Inbox::default()).unwrap();
        scheduler.connect(depot, inbox).unwrap();
        let consumer = scheduler
            .spawn(
                inbox,
                None,
                Some(Box::new(|_, state| Ok(state.message.is_some()))),
            )
            .unwrap();
        let producer = scheduler.spawn(depot, Some("hello".into()), None).unwrap();

        assert_eq!(scheduler.admit_next(), Ok(Some((producer, depot))));
        assert_eq!(scheduler.admit_next(), Ok(None));
        assert_eq!(
            scheduler.train_state(consumer),
            Ok(TrainState::Queued(inbox))
        );

        scheduler.move_to(producer, inbox, None).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((producer, inbox))));
        scheduler
            .with_admitted(producer, |cargo, state| state.message = cargo.take())
            .unwrap();
        scheduler.finish(producer).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((consumer, inbox))));
        scheduler
            .with_admitted(consumer, |cargo, state| *cargo = state.message.take())
            .unwrap();
        scheduler.finish(consumer).unwrap();
        assert!(!scheduler.has_live_trains());
    }

    #[test]
    fn false_guard_does_not_reserve_station() {
        let mut scheduler = Scheduler::<bool, ()>::new();
        let station = scheduler.add_station(false).unwrap();
        let waiting = scheduler
            .spawn(station, (), Some(Box::new(|_, ready| Ok(*ready))))
            .unwrap();
        let arriving = scheduler.spawn(station, (), None).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((arriving, station))));
        scheduler
            .with_admitted(arriving, |_, ready| *ready = true)
            .unwrap();
        scheduler.finish(arriving).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((waiting, station))));
    }

    #[test]
    fn new_arrival_reopens_a_station_with_cached_false_guards() {
        let mut scheduler = Scheduler::<bool, ()>::new();
        let station = scheduler.add_station(false).unwrap();
        let waiting = scheduler.spawn(station, (), Some(Box::new(|_, ready| Ok(*ready)))).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(None));
        assert_eq!(scheduler.admit_next(), Ok(None));
        let producer = scheduler.spawn(station, (), None).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((producer, station))));
        scheduler.with_admitted(producer, |_, ready| *ready = true).unwrap();
        scheduler.finish(producer).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((waiting, station))));
    }

    #[test]
    fn invalid_move_keeps_original_admission() {
        let mut scheduler = Scheduler::<(), ()>::new();
        let first = scheduler.add_station(()).unwrap();
        let second = scheduler.add_station(()).unwrap();
        let train = scheduler.spawn(first, (), None).unwrap();
        scheduler.admit_next().unwrap();
        assert_eq!(
            scheduler.move_to(train, second, None),
            Err(ScheduleError::NoConnection {
                from: first,
                to: second
            })
        );
        assert_eq!(
            scheduler.train_state(train),
            Ok(TrainState::Admitted(first))
        );
    }

    #[test]
    fn move_releases_origin_even_if_destination_is_busy() {
        let mut scheduler = Scheduler::<(), ()>::new();
        let origin = scheduler.add_station(()).unwrap();
        let destination = scheduler.add_station(()).unwrap();
        scheduler.connect(origin, destination).unwrap();
        let holder = scheduler.spawn(destination, (), None).unwrap();
        let mover = scheduler.spawn(origin, (), None).unwrap();
        let follower = scheduler.spawn(origin, (), None).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((mover, origin))));
        assert_eq!(scheduler.admit_next(), Ok(Some((holder, destination))));
        scheduler.move_to(mover, destination, None).unwrap();
        assert_eq!(
            scheduler.train_state(mover),
            Ok(TrainState::Queued(destination))
        );
        assert_eq!(scheduler.admit_next(), Ok(Some((follower, origin))));
        scheduler.finish(holder).unwrap();
        assert_eq!(scheduler.admit_next(), Ok(Some((mover, destination))));
    }

    #[test]
    fn occupied_destination_preserves_both_values() {
        let mut station = Slot::occupied(Vec::<i64>::new());
        let mut cargo = Slot::occupied(vec![1, 2, 3]);
        assert_eq!(
            station.move_from(&mut cargo, |_| true),
            Err(TransferError::OccupiedDestination)
        );
        assert_eq!(station.get(), Some(&Vec::new()));
        assert_eq!(cargo.get(), Some(&vec![1, 2, 3]));
    }

    #[test]
    fn failed_contract_check_preserves_owned_cargo() {
        let mut station = Slot::empty();
        let mut cargo = Slot::occupied(vec![1, 2, 3]);
        assert_eq!(
            station.move_from(&mut cargo, |values| values.len() < 3),
            Err(TransferError::RejectedValue)
        );
        assert_eq!(station.get(), None);
        assert_eq!(cargo.get(), Some(&vec![1, 2, 3]));
    }

    #[test]
    fn list_move_preserves_allocation_and_clears_source() {
        let mut station = Slot::empty();
        let mut cargo = Slot::occupied(vec![1, 2, 3]);
        let old_data = cargo.get().unwrap().as_ptr();
        station.move_from(&mut cargo, |_| true).unwrap();
        assert_eq!(cargo.get(), None);
        assert_eq!(station.get().unwrap().as_ptr(), old_data);
    }

    #[test]
    fn engine_resumes_saved_train_after_nonblocking_park() {
        let mut engine = Engine::<Inbox, Slot<String>>::new();
        let depot = engine.add_station(Inbox::default()).unwrap();
        let inbox = engine.add_station(Inbox::default()).unwrap();
        engine.connect(depot, inbox).unwrap();
        let consumer = engine
            .spawn(
                inbox,
                Slot::empty(),
                Some(Box::new(|_, station| Ok(station.message.is_some()))),
                |cargo, station| {
                    *cargo = Slot::occupied(station.message.take().unwrap());
                    TrainStep::Finish
                },
            )
            .unwrap();
        let mut producer_pc = 0;
        let producer = engine
            .spawn(
                depot,
                Slot::occupied("hello".to_owned()),
                None,
                move |cargo, station| {
                    if producer_pc == 0 {
                        producer_pc = 1;
                        TrainStep::Move {
                            destination: inbox,
                            guard: None,
                        }
                    } else {
                        station.message = Some(cargo.value.take().unwrap());
                        TrainStep::Finish
                    }
                },
            )
            .unwrap();

        assert_eq!(engine.run_one(), Ok(Some(producer)));
        assert_eq!(
            engine.scheduler().train_state(consumer),
            Ok(TrainState::Queued(inbox))
        );
        assert_eq!(engine.run_one(), Ok(Some(producer)));
        assert_eq!(engine.run_one(), Ok(Some(consumer)));
        assert_eq!(engine.run_one(), Ok(None));
        assert!(!engine.scheduler().has_live_trains());
    }

    #[test]
    fn native_workers_run_independent_stations_concurrently() {
        let mut engine = Engine::<(), ()>::new();
        let first = engine.add_station(()).unwrap();
        let second = engine.add_station(()).unwrap();
        let entered = Arc::new(AtomicUsize::new(0));
        let overlap = Arc::new(AtomicBool::new(false));
        for station in [first, second] {
            let entered = Arc::clone(&entered);
            let overlap = Arc::clone(&overlap);
            engine
                .spawn(station, (), None, move |_, _| {
                    entered.fetch_add(1, Ordering::SeqCst);
                    let deadline = Instant::now() + Duration::from_secs(2);
                    while entered.load(Ordering::SeqCst) < 2 && Instant::now() < deadline {
                        thread::yield_now();
                    }
                    if entered.load(Ordering::SeqCst) == 2 {
                        overlap.store(true, Ordering::SeqCst);
                    }
                    TrainStep::Finish
                })
                .unwrap();
        }
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert!(overlap.load(Ordering::SeqCst));
    }

    #[test]
    fn native_worker_pool_parks_false_guard_without_waiting() {
        let mut engine = Engine::<bool, ()>::new();
        let station = engine.add_station(false).unwrap();
        let waiting = engine
            .spawn(
                station,
                (),
                Some(Box::new(|_, ready| Ok(*ready))),
                |_, _| TrainStep::Finish,
            )
            .unwrap();
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Parked));
        assert_eq!(
            engine.scheduler().train_state(waiting),
            Ok(TrainState::Queued(station))
        );
        engine.with_free_station(station, |ready| *ready = true).unwrap();
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert_eq!(engine.scheduler().train_state(waiting), Ok(TrainState::Finished));
    }

    #[test]
    fn false_guard_is_rechecked_only_after_destination_changes() {
        let mut engine = Engine::<bool, ()>::new();
        let inbox = engine.add_station(false).unwrap();
        let unrelated = engine.add_station(false).unwrap();
        let checks = Arc::new(AtomicUsize::new(0));
        let guard_checks = Arc::clone(&checks);
        let waiting = engine.spawn(inbox, (), Some(Box::new(move |_, ready| {
            guard_checks.fetch_add(1, Ordering::SeqCst);
            Ok(*ready)
        })), |_, _| TrainStep::Finish).unwrap();
        for _ in 0..12 {
            engine.spawn(unrelated, (), None, |_, _| TrainStep::Finish).unwrap();
        }
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Parked));
        assert_eq!(checks.load(Ordering::SeqCst), 1);
        assert_eq!(engine.scheduler().train_state(waiting), Ok(TrainState::Queued(inbox)));
        engine.with_free_station(inbox, |ready| *ready = true).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Completed));
        assert_eq!(checks.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn join_parks_without_holding_worker_or_station() {
        let mut engine = Engine::<(), ()>::new();
        let waiting_station = engine.add_station(()).unwrap();
        let target_station = engine.add_station(()).unwrap();
        let order = Arc::new(Mutex::new(Vec::new()));
        let target_order = Arc::clone(&order);
        let target = engine.spawn(target_station, (), None, move |_, _| {
            target_order.lock().unwrap().push("target");
            TrainStep::Finish
        }).unwrap();
        let waiter_order = Arc::clone(&order);
        let mut joined = false;
        let waiter = engine.spawn(waiting_station, (), None, move |_, _| {
            if !joined {
                joined = true;
                TrainStep::Join { target }
            } else {
                waiter_order.lock().unwrap().push("waiter");
                TrainStep::Finish
            }
        }).unwrap();
        let other_order = Arc::clone(&order);
        engine.spawn(waiting_station, (), None, move |_, _| {
            other_order.lock().unwrap().push("other");
            TrainStep::Finish
        }).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Completed));
        assert_eq!(engine.scheduler().train_state(waiter), Ok(TrainState::Finished));
        let order = order.lock().unwrap();
        assert_eq!(order.len(), 3);
        assert!(order.iter().position(|event| *event == "other")
            < order.iter().position(|event| *event == "waiter"));
        assert!(order.iter().position(|event| *event == "target")
            < order.iter().position(|event| *event == "waiter"));
    }

    #[test]
    fn cancelling_in_flight_target_waits_for_its_state_to_return() {
        let mut engine = Engine::<(), i32>::new();
        let target_station = engine.add_station(()).unwrap();
        let caller_station = engine.add_station(()).unwrap();
        let target = engine.spawn(target_station, 7, None, |cargo, _| {
            *cargo += 1;
            TrainStep::Finish
        }).unwrap();
        engine.handles.insert(42, target);
        engine.spawn(caller_station, 0, None, |_, _| TrainStep::Finish).unwrap();
        let mut target_work = engine.dispatch_next().unwrap().unwrap();
        assert_eq!(target_work.train_id, target);
        assert_eq!(engine.scheduler().train_state(target), Ok(TrainState::Admitted(target_station)));
        let caller_work = engine.dispatch_next().unwrap().unwrap();
        engine.complete(caller_work, TrainStep::CancelHandle {
            target: 42, then: Box::new(TrainStep::Finish),
        }).unwrap();
        assert_eq!(engine.scheduler().train_state(target), Ok(TrainState::Admitted(target_station)));
        let outcome = target_work.resume();
        engine.complete(target_work, outcome).unwrap();
        assert_eq!(engine.scheduler().train_state(target), Ok(TrainState::Cancelled));
        assert_eq!(engine.recover_cancelled_baggage(target).unwrap(), Some(8));
        assert_eq!(engine.recover_cancelled_baggage(target).unwrap(), None);
    }

    #[test]
    fn recovering_cargo_resumes_caller_before_new_station_arrivals() {
        let mut engine = Engine::<Option<i32>, Option<i32>>::new();
        let station = engine.add_station(None).unwrap();
        let target = engine.spawn(station, Some(7), None, |_, _| TrainStep::Finish).unwrap();
        engine.handles.insert(8, target);
        engine.cancel(target).unwrap();
        let caller = engine.spawn(station, None, None, |_, _| TrainStep::Finish).unwrap();
        let other = engine.spawn(station, None, None, |_, _| TrainStep::Finish).unwrap();
        let caller_work = engine.dispatch_next().unwrap().unwrap();
        assert_eq!(caller_work.train_id, caller);
        engine.complete(caller_work, TrainStep::RecoverHandle {
            target: 8,
            operation: Box::new(|cargo, station| {
                *station = cargo.take();
                Ok(())
            }),
        }).unwrap();
        assert_eq!(engine.scheduler().train_state(caller), Ok(TrainState::Queued(station)));
        assert_eq!(engine.scheduler().train_state(other), Ok(TrainState::Queued(station)));
        let next = engine.dispatch_next().unwrap().unwrap();
        assert_eq!(next.train_id, caller);
        assert_eq!(next.station, Some(7));
        engine.complete(next, TrainStep::Finish).unwrap();
        assert_eq!(engine.recover_cancelled_baggage(target).unwrap(), Some(None));
    }

    #[test]
    fn cancelling_join_target_wakes_waiter() {
        let mut engine = Engine::<(), ()>::new();
        let station = engine.add_station(()).unwrap();
        let target = engine.spawn(station, (), Some(Box::new(|_, _| Ok(false))),
            |_, _| TrainStep::Finish).unwrap();
        let mut joined = false;
        let waiter = engine.spawn(station, (), None, move |_, _| {
            if !joined {
                joined = true;
                TrainStep::Join { target }
            } else {
                TrainStep::Finish
            }
        }).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Parked));
        assert_eq!(engine.scheduler().train_state(waiter),
            Ok(TrainState::WaitingFor { target, station }));
        engine.cancel(target).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Completed));
        assert_eq!(engine.scheduler().train_state(waiter), Ok(TrainState::Finished));
    }

    #[test]
    fn cancelling_join_waiter_does_not_cancel_target_or_requeue_waiter() {
        let mut engine = Engine::<bool, ()>::new();
        let waiting_station = engine.add_station(false).unwrap();
        let target_station = engine.add_station(false).unwrap();
        let target = engine.spawn(target_station, (), Some(Box::new(|_, ready| Ok(*ready))),
            |_, _| TrainStep::Finish).unwrap();
        let waiter = engine.spawn(waiting_station, (), None,
            move |_, _| TrainStep::Join { target }).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Parked));
        assert_eq!(engine.scheduler().train_state(waiter),
            Ok(TrainState::WaitingFor { target, station: waiting_station }));
        engine.cancel(waiter).unwrap();
        assert_eq!(engine.scheduler().train_state(waiter), Ok(TrainState::Cancelled));
        assert_eq!(engine.scheduler().train_state(target), Ok(TrainState::Queued(target_station)));
        engine.with_free_station(target_station, |ready| *ready = true).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Completed));
        assert_eq!(engine.scheduler().train_state(target), Ok(TrainState::Finished));
        assert_eq!(engine.scheduler().train_state(waiter), Ok(TrainState::Cancelled));
    }

    #[test]
    fn invalid_join_keeps_station_and_train_admitted() {
        let mut scheduler = Scheduler::<(), ()>::new();
        let station = scheduler.add_station(()).unwrap();
        let train = scheduler.spawn(station, (), None).unwrap();
        assert_eq!(scheduler.admit_next().unwrap(), Some((train, station)));
        assert_eq!(scheduler.join(train, train), Err(ScheduleError::JoinSelf));
        assert_eq!(scheduler.join(train, TrainId(999)), Err(ScheduleError::UnknownTrain));
        assert_eq!(scheduler.train_state(train), Ok(TrainState::Admitted(station)));
        assert_eq!(scheduler.with_admitted(train, |_, _| 42), Ok(42));
    }

    #[test]
    fn join_cycle_is_rejected_without_releasing_station() {
        let mut scheduler = Scheduler::<(), ()>::new();
        let first_station = scheduler.add_station(()).unwrap();
        let second_station = scheduler.add_station(()).unwrap();
        let first = scheduler.spawn(first_station, (), None).unwrap();
        let second = scheduler.spawn(second_station, (), None).unwrap();
        assert_eq!(scheduler.admit_next().unwrap(), Some((first, first_station)));
        scheduler.join(first, second).unwrap();
        assert_eq!(scheduler.admit_next().unwrap(), Some((second, second_station)));
        assert_eq!(scheduler.join(second, first),
            Err(ScheduleError::JoinCycle { train: second, target: first }));
        assert_eq!(scheduler.train_state(second), Ok(TrainState::Admitted(second_station)));
        scheduler.finish(second).unwrap();
        assert_eq!(scheduler.train_state(first), Ok(TrainState::Queued(first_station)));
    }

    #[test]
    fn cyclic_join_cancels_offender_and_wakes_existing_waiter() {
        let mut engine = Engine::<(), ()>::new();
        let first_station = engine.add_station(()).unwrap();
        let second_station = engine.add_station(()).unwrap();
        let second_id = Arc::new(Mutex::new(None));
        let first_target = Arc::clone(&second_id);
        let mut first_resumed = false;
        let first = engine.spawn(first_station, (), None, move |_, _| {
            if first_resumed {
                TrainStep::Finish
            } else {
                first_resumed = true;
                TrainStep::Join { target: first_target.lock().unwrap().unwrap() }
            }
        }).unwrap();
        let second = engine.spawn(second_station, (), None,
            move |_, _| TrainStep::Join { target: first }).unwrap();
        *second_id.lock().unwrap() = Some(second);
        let report = engine.run_workers_report(1).unwrap();
        assert_eq!(report.status, PoolRun::Completed);
        assert_eq!(report.errors, vec![ScheduleError::JoinCycle { train: second, target: first }]);
        assert_eq!(engine.scheduler().train_state(second), Ok(TrainState::Cancelled));
        assert_eq!(engine.scheduler().train_state(first), Ok(TrainState::Finished));
    }

    #[test]
    fn failed_join_target_wakes_waiter_in_same_worker_run() {
        let mut engine = Engine::<(), ()>::new();
        let waiting_station = engine.add_station(()).unwrap();
        let target_station = engine.add_station(()).unwrap();
        let target = engine.spawn(target_station, (), None,
            |_, _| TrainStep::Fail("bad work".to_owned())).unwrap();
        let mut joined = false;
        let waiter = engine.spawn(waiting_station, (), None, move |_, _| {
            if !joined {
                joined = true;
                TrainStep::Join { target }
            } else {
                TrainStep::Finish
            }
        }).unwrap();
        let report = engine.run_workers_report(1).unwrap();
        assert_eq!(report.status, PoolRun::Completed);
        assert_eq!(report.errors, vec![ScheduleError::ContinuationFailed {
            train: target, reason: "bad work".to_owned(),
        }]);
        assert_eq!(engine.scheduler().train_state(waiter), Ok(TrainState::Finished));
    }

    #[test]
    fn excessive_worker_request_is_bounded_by_station_capacity() {
        let mut engine = Engine::<(), ()>::new();
        let station = engine.add_station(()).unwrap();
        let train = engine.spawn(station, (), None, |_, _| TrainStep::Finish).unwrap();
        assert_eq!(engine.run_workers(usize::MAX), Ok(PoolRun::Completed));
        assert_eq!(engine.scheduler().train_state(train), Ok(TrainState::Finished));
    }

    #[test]
    fn many_parked_trains_do_not_hold_workers_or_block_a_producer() {
        let mut engine = Engine::<bool, ()>::new();
        let station = engine.add_station(false).unwrap();
        let completed = Arc::new(AtomicUsize::new(0));
        for _ in 0..256 {
            let completed = Arc::clone(&completed);
            engine.spawn(
                station,
                (),
                Some(Box::new(|_, ready| Ok(*ready))),
                move |_, _| {
                    completed.fetch_add(1, Ordering::SeqCst);
                    TrainStep::Finish
                },
            ).unwrap();
        }
        engine.spawn(station, (), None, |_, ready| {
            *ready = true;
            TrainStep::Finish
        }).unwrap();
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert_eq!(completed.load(Ordering::SeqCst), 256);
    }

    #[test]
    fn train_can_spawn_a_child_that_parks_without_blocking_workers() {
        let mut engine = Engine::<bool, ()>::new();
        let station = engine.add_station(false).unwrap();
        let completed = Arc::new(AtomicUsize::new(0));
        let child_completed = Arc::clone(&completed);
        engine.spawn(station, (), None, move |_, _| {
            let completed = Arc::clone(&child_completed);
            TrainStep::Spawn {
                start: station,
                baggage: (),
                guard: Some(Box::new(|_, ready| Ok(*ready))),
                label: None,
                handle: None,
                continuation: Box::new(move |_, _| {
                    completed.fetch_add(1, Ordering::SeqCst);
                    TrainStep::Finish
                }),
                then: Box::new(TrainStep::Finish),
            }
        }).unwrap();
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Parked));
        engine.with_free_station(station, |ready| *ready = true).unwrap();
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert_eq!(completed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn duplicate_public_handle_does_not_replace_first_child() {
        let mut engine = Engine::<(), ()>::new();
        let station = engine.add_station(()).unwrap();
        engine.spawn(station, (), None, move |_, _| TrainStep::Spawn {
            start: station, baggage: (), guard: None, label: None, handle: Some(7),
            continuation: Box::new(|_, _| TrainStep::Finish),
            then: Box::new(TrainStep::Spawn {
                start: station, baggage: (), guard: None, label: None, handle: Some(7),
                continuation: Box::new(|_, _| TrainStep::Finish),
                then: Box::new(TrainStep::Finish),
            }),
        }).unwrap();
        let report = engine.run_workers_report(1).unwrap();
        assert_eq!(report.errors, vec![ScheduleError::DuplicateTrainHandle(7)]);
        let spawned = engine.drain_spawned();
        assert_eq!(spawned.len(), 1);
        assert_eq!(engine.train_id_for_handle(7), Some(spawned[0].0));
        assert_eq!(engine.train_id_for_handle(8), None);
    }

    #[test]
    fn parked_train_can_be_cancelled_and_its_baggage_recovered_once() {
        let mut engine = Engine::<bool, Vec<i64>>::new();
        let station = engine.add_station(false).unwrap();
        let waiting = engine.spawn(
            station,
            vec![42],
            Some(Box::new(|_, ready| Ok(*ready))),
            |_, _| TrainStep::Finish,
        ).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Parked));
        engine.cancel(waiting).unwrap();
        assert_eq!(engine.run_workers(1), Ok(PoolRun::Completed));
        assert_eq!(engine.recover_cancelled_baggage(waiting), Ok(Some(vec![42])));
        assert_eq!(engine.recover_cancelled_baggage(waiting), Ok(None));
    }

    #[test]
    fn host_cannot_change_station_occupied_by_train() {
        let mut scheduler = Scheduler::<i64, ()>::new();
        let station = scheduler.add_station(1).unwrap();
        scheduler.spawn(station, (), None).unwrap();
        scheduler.admit_next().unwrap();
        assert_eq!(
            scheduler.with_free_station(station, |value| *value = 2),
            Err(ScheduleError::StationOccupied)
        );
        assert_eq!(scheduler.stations[station.0].state, Some(1));
    }

    #[test]
    fn native_workers_never_share_one_station() {
        let mut engine = Engine::<(), ()>::new();
        let station = engine.add_station(()).unwrap();
        let active = Arc::new(AtomicUsize::new(0));
        let violation = Arc::new(AtomicBool::new(false));
        for _ in 0..2 {
            let active = Arc::clone(&active);
            let violation = Arc::clone(&violation);
            engine
                .spawn(station, (), None, move |_, _| {
                    if active.fetch_add(1, Ordering::SeqCst) != 0 {
                        violation.store(true, Ordering::SeqCst);
                    }
                    thread::sleep(Duration::from_millis(15));
                    active.fetch_sub(1, Ordering::SeqCst);
                    TrainStep::Finish
                })
                .unwrap();
        }
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert!(!violation.load(Ordering::SeqCst));
    }

    #[test]
    fn worker_pool_wakes_guard_after_station_changes() {
        let mut engine = Engine::<Option<i64>, ()>::new();
        let station = engine.add_station(None).unwrap();
        let reader = engine
            .spawn(
                station,
                (),
                Some(Box::new(|_, message| Ok(message.is_some()))),
                |_, message| {
                    assert_eq!(message.take(), Some(42));
                    TrainStep::Finish
                },
            )
            .unwrap();
        engine
            .spawn(station, (), None, |_, message| {
                *message = Some(42);
                TrainStep::Finish
            })
            .unwrap();
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert_eq!(
            engine.scheduler().train_state(reader),
            Ok(TrainState::Finished)
        );
    }

    #[test]
    fn panic_cancels_train_and_releases_station() {
        let mut engine = Engine::<(), ()>::new();
        let station = engine.add_station(()).unwrap();
        let failed = engine
            .spawn(station, (), None, |_, _| panic!("train failed"))
            .unwrap();
        let survivor = engine
            .spawn(station, (), None, |_, _| TrainStep::Finish)
            .unwrap();
        assert_eq!(engine.run_one(), Err(ScheduleError::ContinuationPanicked));
        assert_eq!(
            engine.scheduler().train_state(failed),
            Ok(TrainState::Cancelled)
        );
        assert_eq!(engine.run_one(), Ok(Some(survivor)));
    }

    #[test]
    fn failed_continuation_releases_station_and_preserves_baggage() {
        let mut engine = Engine::<(), Vec<i64>>::new();
        let station = engine.add_station(()).unwrap();
        let failed = engine
            .spawn(station, vec![1, 2], None, |cargo, _| {
                cargo.push(3);
                TrainStep::Fail("bad input".to_owned())
            })
            .unwrap();
        let survivor = engine
            .spawn(station, vec![], None, |_, _| TrainStep::Finish)
            .unwrap();
        assert_eq!(
            engine.run_one(),
            Err(ScheduleError::ContinuationFailed {
                train: failed,
                reason: "bad input".to_owned(),
            })
        );
        assert_eq!(engine.scheduler().train_state(failed), Ok(TrainState::Cancelled));
        assert_eq!(engine.recover_cancelled_baggage(failed), Ok(Some(vec![1, 2, 3])));
        assert_eq!(engine.recover_cancelled_baggage(failed), Ok(None));
        assert_eq!(engine.run_one(), Ok(Some(survivor)));
    }

    #[test]
    fn worker_pool_reports_train_failure_without_losing_private_state() {
        let mut engine = Engine::<(), String>::new();
        let station = engine.add_station(()).unwrap();
        let failed = engine
            .spawn(station, "cargo".to_owned(), None, |_, _| {
                TrainStep::Fail("APL runtime error".to_owned())
            })
            .unwrap();
        assert_eq!(
            engine.run_workers(2),
            Err(ScheduleError::ContinuationFailed {
                train: failed,
                reason: "APL runtime error".to_owned(),
            })
        );
        assert_eq!(
            engine.recover_cancelled_baggage(failed),
            Ok(Some("cargo".to_owned()))
        );
    }

    #[test]
    fn worker_report_drains_survivors_and_retains_every_failure() {
        let mut engine = Engine::<(), Vec<i64>>::new();
        let station = engine.add_station(()).unwrap();
        let first = engine.spawn(station, vec![1], None, |cargo, _| {
            cargo.push(10);
            TrainStep::Fail("first".to_owned())
        }).unwrap();
        let second = engine.spawn(station, vec![2], None, |cargo, _| {
            cargo.push(20);
            TrainStep::Fail("second".to_owned())
        }).unwrap();
        let survivor = engine.spawn(station, vec![3], None, |cargo, _| {
            cargo.push(30);
            TrainStep::Finish
        }).unwrap();
        let report = engine.run_workers_report(2).unwrap();
        assert_eq!(report.status, PoolRun::Completed);
        assert_eq!(report.errors, vec![
            ScheduleError::ContinuationFailed { train: first, reason: "first".to_owned() },
            ScheduleError::ContinuationFailed { train: second, reason: "second".to_owned() },
        ]);
        assert_eq!(engine.recover_cancelled_baggage(first).unwrap(), Some(vec![1, 10]));
        assert_eq!(engine.recover_cancelled_baggage(second).unwrap(), Some(vec![2, 20]));
        assert_eq!(engine.take_finished_baggage(survivor).unwrap(), Some(vec![3, 30]));
    }

    #[test]
    fn failed_guard_does_not_hold_worker_or_hide_parked_train() {
        let mut engine = Engine::<bool, ()>::new();
        let station = engine.add_station(false).unwrap();
        let failed = engine.spawn(station, (), Some(Box::new(|_, _| Err("bad guard".to_owned()))),
            |_, _| TrainStep::Finish).unwrap();
        let parked = engine.spawn(station, (), Some(Box::new(|_, ready| Ok(*ready))),
            |_, _| TrainStep::Finish).unwrap();
        let report = engine.run_workers_report(1).unwrap();
        assert_eq!(report.status, PoolRun::Parked);
        assert_eq!(report.errors, vec![ScheduleError::GuardFailed {
            train: failed, reason: "bad guard".to_owned(),
        }]);
        assert_eq!(engine.scheduler().train_state(failed), Ok(TrainState::Cancelled));
        assert_eq!(engine.scheduler().train_state(parked), Ok(TrainState::Queued(station)));
        engine.with_free_station(station, |ready| *ready = true).unwrap();
        assert_eq!(engine.run_workers_report(1).unwrap().status, PoolRun::Completed);
        assert_eq!(engine.scheduler().train_state(parked), Ok(TrainState::Finished));
    }

    #[test]
    fn failing_guard_cancels_only_its_train_and_keeps_baggage() {
        let mut scheduler = Scheduler::<(), Vec<i64>>::new();
        let station = scheduler.add_station(()).unwrap();
        let failed = scheduler
            .spawn(
                station,
                vec![1, 2],
                Some(Box::new(|_, _| Err("guard division by zero".to_owned()))),
            )
            .unwrap();
        let survivor = scheduler.spawn(station, vec![3], None).unwrap();
        assert_eq!(
            scheduler.admit_next(),
            Err(ScheduleError::GuardFailed {
                train: failed,
                reason: "guard division by zero".to_owned(),
            })
        );
        assert_eq!(scheduler.train_state(failed), Ok(TrainState::Cancelled));
        assert_eq!(scheduler.trains[failed.0].baggage, Some(vec![1, 2]));
        assert_eq!(scheduler.admit_next(), Ok(Some((survivor, station))));
    }

    #[test]
    fn panicking_guard_does_not_poison_worker_pool() {
        let mut engine = Engine::<(), ()>::new();
        let station = engine.add_station(()).unwrap();
        let failed = engine
            .spawn(
                station,
                (),
                Some(Box::new(|_, _| panic!("guard failed"))),
                |_, _| TrainStep::Finish,
            )
            .unwrap();
        let survivor = engine
            .spawn(station, (), None, |_, _| TrainStep::Finish)
            .unwrap();
        assert_eq!(
            engine.run_workers(2),
            Err(ScheduleError::GuardPanicked { train: failed })
        );
        assert_eq!(
            engine.scheduler().train_state(failed),
            Ok(TrainState::Cancelled)
        );
        assert_eq!(engine.run_workers(2), Ok(PoolRun::Completed));
        assert_eq!(
            engine.scheduler().train_state(survivor),
            Ok(TrainState::Finished)
        );
    }
}
