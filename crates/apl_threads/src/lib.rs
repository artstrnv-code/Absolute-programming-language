//! Cooperative station admission for APL virtual trains.
//!
//! A queued train has no native thread waiting for it. The host keeps its
//! continuation and calls `admit_next` when it can run more work. This module
//! owns scheduling state; parsing, value protection, and continuation lowering
//! belong to the compiler and runtime layers.

use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StationId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TrainId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainState {
    Queued(StationId),
    Admitted(StationId),
    Finished,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleError {
    GraphSealed,
    UnknownStation,
    UnknownTrain,
    NotAdmitted,
    NoConnection { from: StationId, to: StationId },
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

/// The only inputs to an admission guard are the requesting train's baggage
/// and the destination station's state. APL's checker will also have to reject
/// secret-dependent guards before constructing one of these callbacks.
pub type Guard<S, T> = Box<dyn Fn(&T, &S) -> bool>;

struct Station<S> {
    state: S,
    outgoing: Vec<StationId>,
    occupant: Option<TrainId>,
    queue: VecDeque<TrainId>,
}

struct Train<S, T> {
    baggage: T,
    state: TrainState,
    guard: Option<Guard<S, T>>,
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
            state,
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
            baggage,
            state: TrainState::Queued(start),
            guard,
        });
        self.stations[start.0].queue.push_back(id);
        Ok(id)
    }

    /// Admits an eligible queued train at a free station. The search skips
    /// false guards, preserving FIFO among eligible trains from each edge.
    /// Free stations are scanned round-robin so one busy route cannot stop
    /// unrelated work.
    pub fn admit_next(&mut self) -> Option<(TrainId, StationId)> {
        let count = self.stations.len();
        for offset in 0..count {
            let station_id = StationId((self.next_station + offset) % count);
            let station = &self.stations[station_id.0];
            if station.occupant.is_some() {
                continue;
            }
            let candidate = station.queue.iter().position(|train_id| {
                let train = &self.trains[train_id.0];
                train
                    .guard
                    .as_ref()
                    .is_none_or(|guard| guard(&train.baggage, &station.state))
            });
            let Some(position) = candidate else {
                continue;
            };
            let train_id = self.stations[station_id.0]
                .queue
                .remove(position)
                .expect("candidate was in station queue");
            self.stations[station_id.0].occupant = Some(train_id);
            self.trains[train_id.0].state = TrainState::Admitted(station_id);
            self.trains[train_id.0].guard = None;
            self.next_station = (station_id.0 + 1) % count;
            return Some((train_id, station_id));
        }
        None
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
        Ok(work(&mut train.baggage, &mut station.state))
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
        let train = &mut self.trains[train_id.0];
        train.state = TrainState::Queued(destination);
        train.guard = guard;
        self.stations[destination.0].queue.push_back(train_id);
        Ok(())
    }

    pub fn finish(&mut self, train_id: TrainId) -> Result<(), ScheduleError> {
        let station_id = self.admitted_station(train_id)?;
        self.stations[station_id.0].occupant = None;
        self.trains[train_id.0].state = TrainState::Finished;
        Ok(())
    }

    /// Cancellation releases an occupied station or removes a parked train.
    pub fn cancel(&mut self, train_id: TrainId) -> Result<(), ScheduleError> {
        let state = self.train_state(train_id)?;
        match state {
            TrainState::Admitted(station_id) => self.stations[station_id.0].occupant = None,
            TrainState::Queued(station_id) => self.stations[station_id.0]
                .queue
                .retain(|candidate| *candidate != train_id),
            TrainState::Finished | TrainState::Cancelled => return Ok(()),
        }
        self.trains[train_id.0].guard = None;
        self.trains[train_id.0].state = TrainState::Cancelled;
        Ok(())
    }

    pub fn train_state(&self, train_id: TrainId) -> Result<TrainState, ScheduleError> {
        self.trains
            .get(train_id.0)
            .map(|train| train.state)
            .ok_or(ScheduleError::UnknownTrain)
    }

    pub fn has_live_trains(&self) -> bool {
        self.trains
            .iter()
            .any(|train| matches!(train.state, TrainState::Queued(_) | TrainState::Admitted(_)))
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
}

/// The result of resuming a train's saved continuation once. Compiled APL
/// station bodies will produce one of these at each suspension point.
pub enum TrainStep<S, T> {
    Move {
        destination: StationId,
        guard: Option<Guard<S, T>>,
    },
    Finish,
}

type Continuation<S, T> = Box<dyn FnMut(&mut T, &mut S) -> TrainStep<S, T>>;

/// A cooperative execution loop. A continuation is stored separately from a
/// native worker; when admission fails, `run_one` returns immediately and all
/// queued continuations remain available for a later call.
pub struct Engine<S, T> {
    scheduler: Scheduler<S, T>,
    continuations: Vec<Continuation<S, T>>,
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
        }
    }

    pub fn scheduler(&self) -> &Scheduler<S, T> {
        &self.scheduler
    }

    pub fn add_station(&mut self, state: S) -> Result<StationId, ScheduleError> {
        self.scheduler.add_station(state)
    }

    pub fn connect(&mut self, from: StationId, to: StationId) -> Result<(), ScheduleError> {
        self.scheduler.connect(from, to)
    }

    pub fn spawn(
        &mut self,
        start: StationId,
        baggage: T,
        guard: Option<Guard<S, T>>,
        continuation: impl FnMut(&mut T, &mut S) -> TrainStep<S, T> + 'static,
    ) -> Result<TrainId, ScheduleError> {
        let id = self.scheduler.spawn(start, baggage, guard)?;
        debug_assert_eq!(id.0, self.continuations.len());
        self.continuations.push(Box::new(continuation));
        Ok(id)
    }

    pub fn run_one(&mut self) -> Result<Option<TrainId>, ScheduleError> {
        let Some((train_id, _)) = self.scheduler.admit_next() else {
            return Ok(None);
        };
        let continuation = &mut self.continuations[train_id.0];
        let step = self
            .scheduler
            .with_admitted(train_id, |baggage, station| continuation(baggage, station))?;
        let result = match step {
            TrainStep::Move { destination, guard } => {
                self.scheduler.move_to(train_id, destination, guard)
            }
            TrainStep::Finish => self.scheduler.finish(train_id),
        };
        if result.is_err() {
            // A malformed route must not leave the station permanently held.
            self.scheduler.cancel(train_id)?;
        }
        result?;
        Ok(Some(train_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                Some(Box::new(|_, state| state.message.is_some())),
            )
            .unwrap();
        let producer = scheduler.spawn(depot, Some("hello".into()), None).unwrap();

        assert_eq!(scheduler.admit_next(), Some((producer, depot)));
        assert_eq!(scheduler.admit_next(), None);
        assert_eq!(
            scheduler.train_state(consumer),
            Ok(TrainState::Queued(inbox))
        );

        scheduler.move_to(producer, inbox, None).unwrap();
        assert_eq!(scheduler.admit_next(), Some((producer, inbox)));
        scheduler
            .with_admitted(producer, |cargo, state| state.message = cargo.take())
            .unwrap();
        scheduler.finish(producer).unwrap();
        assert_eq!(scheduler.admit_next(), Some((consumer, inbox)));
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
            .spawn(station, (), Some(Box::new(|_, ready| *ready)))
            .unwrap();
        let arriving = scheduler.spawn(station, (), None).unwrap();
        assert_eq!(scheduler.admit_next(), Some((arriving, station)));
        scheduler
            .with_admitted(arriving, |_, ready| *ready = true)
            .unwrap();
        scheduler.finish(arriving).unwrap();
        assert_eq!(scheduler.admit_next(), Some((waiting, station)));
    }

    #[test]
    fn invalid_move_keeps_original_admission() {
        let mut scheduler = Scheduler::<(), ()>::new();
        let first = scheduler.add_station(()).unwrap();
        let second = scheduler.add_station(()).unwrap();
        let train = scheduler.spawn(first, (), None).unwrap();
        scheduler.admit_next();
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
        assert_eq!(scheduler.admit_next(), Some((mover, origin)));
        assert_eq!(scheduler.admit_next(), Some((holder, destination)));
        scheduler.move_to(mover, destination, None).unwrap();
        assert_eq!(
            scheduler.train_state(mover),
            Ok(TrainState::Queued(destination))
        );
        assert_eq!(scheduler.admit_next(), Some((follower, origin)));
        scheduler.finish(holder).unwrap();
        assert_eq!(scheduler.admit_next(), Some((mover, destination)));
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
                Some(Box::new(|_, station| station.message.is_some())),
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
}
