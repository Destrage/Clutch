//! Streaming to several destinations at once. Destinations with identical encoder settings
//! share one encoder session (recordings too, see [`crate::hub`]); each destination has its
//! own connection, send queue, stats, reconnect logic and stop switch, so one failing never
//! disturbs the others.

use crate::MediaError;
use crate::ffmpeg;
use crate::hub::{Kind, Subscription};
use crate::output::OutputStats;
use crate::settings::{StreamSettings, redact};
use crate::stream::{DestinationStats, NetSpec, SendQueue, StreamState};
use estream_engine::Engine;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// A place to stream to.
#[derive(Clone, Debug, PartialEq)]
pub struct Destination {
    pub name: String,
    pub settings: StreamSettings,
}

/// A destination within a running [`MultiStream`].
pub struct LiveDestination {
    pub stats: Arc<DestinationStats>,
    own_stop: Arc<AtomicBool>,
    /// `None` if the destination never started (invalid settings or encoder failure).
    queue: Option<Arc<SendQueue<ffmpeg::Packet>>>,
    /// Its place in an encoder session (`None` once it has left).
    subscription: Option<Subscription>,
    started: Instant,
}

impl LiveDestination {
    pub fn name(&self) -> &str {
        &self.stats.name
    }

    pub fn state(&self) -> StreamState {
        if self.queue.is_none() || self.own_stop.load(Ordering::Acquire) {
            StreamState::Stopped
        } else {
            self.stats.network.state()
        }
    }

    /// Streaming, connecting or reconnecting.
    pub fn is_active(&self) -> bool {
        self.state() != StreamState::Stopped
    }

    pub fn error(&self) -> Option<String> {
        self.stats.error()
    }

    /// Time since this destination was (re)started.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

/// A live stream to one or more destinations.
pub struct MultiStream {
    destinations: Vec<LiveDestination>,
    started: Instant,
}

impl MultiStream {
    /// Starts every destination. Invalid ones are kept with their error so the user can see
    /// what to fix; starting fails only if none of them could start.
    pub fn start(engine: &Engine, destinations: &[Destination]) -> Result<Self, MediaError> {
        let mut multi = Self {
            destinations: Vec::new(),
            started: Instant::now(),
        };
        for d in destinations {
            let live = launch(engine, d);
            multi.destinations.push(live);
        }
        if !multi.destinations.iter().any(LiveDestination::is_active) {
            let problems: Vec<String> = multi
                .destinations
                .iter()
                .filter_map(|d| d.error().map(|e| format!("{}: {e}", d.name())))
                .collect();
            multi.stop_in_background(engine);
            return Err(MediaError::Engine(if problems.is_empty() {
                "No stream destinations are enabled".into()
            } else {
                problems.join("; ")
            }));
        }
        Ok(multi)
    }

    /// Adds a destination while live; it joins a matching encoder or gets its own.
    pub fn add_destination(&mut self, engine: &Engine, d: &Destination) -> usize {
        let live = launch(engine, d);
        self.destinations.push(live);
        self.destinations.len() - 1
    }

    /// Starts destination `index` again (e.g. after it was stopped or failed), possibly with
    /// new settings. Other destinations are not touched.
    pub fn restart_destination(&mut self, engine: &Engine, index: usize, d: &Destination) {
        if index >= self.destinations.len() {
            return;
        }
        self.stop_destination(engine, index);
        let live = launch(engine, d);
        self.destinations[index] = live;
    }

    /// Ends one destination; the others continue.
    pub fn stop_destination(&mut self, engine: &Engine, index: usize) {
        if let Some(d) = self.destinations.get(index) {
            d.own_stop.store(true, Ordering::Release);
            if let Some(q) = &d.queue {
                q.close();
            }
            tracing::info!(name = %d.name(), "stream destination stopped");
        }
        self.poll(engine);
    }

    /// Updates encoder counters and lets destinations that stopped leave their encoder.
    pub fn poll(&mut self, engine: &Engine) {
        for d in &mut self.destinations {
            let active = d.is_active();
            match &d.subscription {
                Some(s) if active => s.update_dropped(engine),
                Some(_) => {
                    if let Some(s) = d.subscription.take() {
                        s.stop_in_background(engine);
                    }
                }
                None => {}
            }
        }
    }

    pub fn destinations(&self) -> &[LiveDestination] {
        &self.destinations
    }

    /// Encoder statistics (frames, encoder lag, encoder name) feeding destination `index`.
    pub fn encoder_stats(&self, index: usize) -> Option<&Arc<OutputStats>> {
        self.destinations
            .get(index)?
            .subscription
            .as_ref()
            .map(|s| &s.stats)
    }

    /// One destination's encoder statistics per encoder session in use.
    pub fn encoders(&self) -> Vec<&Arc<OutputStats>> {
        let mut seen = Vec::new();
        let mut stats = Vec::new();
        for s in self
            .destinations
            .iter()
            .filter_map(|d| d.subscription.as_ref())
        {
            if !seen.contains(&s.session()) {
                seen.push(s.session());
                stats.push(&s.stats);
            }
        }
        stats
    }

    /// Number of video encoders the destinations use.
    pub fn encoder_count(&self) -> usize {
        self.encoders().len()
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// True while any destination is streaming, connecting or reconnecting.
    pub fn is_active(&self) -> bool {
        self.destinations.iter().any(LiveDestination::is_active)
    }

    /// Stops everything and waits for connections to close.
    pub fn stop(mut self, engine: &Engine) -> Result<(), MediaError> {
        let mut subscriptions: Vec<Subscription> = self
            .destinations
            .iter_mut()
            .filter_map(|d| d.subscription.take())
            .collect();
        // Leave all first so every connection winds down in parallel.
        for s in &mut subscriptions {
            s.detach(engine);
        }
        let mut result = Ok(());
        for s in subscriptions {
            if let Err(e) = s.join() {
                result = Err(e);
            }
        }
        result
    }

    /// Stops everything without blocking the caller.
    pub fn stop_in_background(mut self, engine: &Engine) {
        for d in &mut self.destinations {
            if let Some(s) = d.subscription.take() {
                s.stop_in_background(engine);
            }
        }
    }
}

fn launch(engine: &Engine, d: &Destination) -> LiveDestination {
    let stats = Arc::new(DestinationStats {
        name: d.name.clone(),
        destination: redact(&d.settings.url()),
        ..Default::default()
    });
    let mut live = LiveDestination {
        stats: stats.clone(),
        own_stop: Arc::new(AtomicBool::new(false)),
        queue: None,
        subscription: None,
        started: Instant::now(),
    };
    if let Err(problem) = d.settings.validate() {
        stats.set_error(problem);
        stats.network.set_state(StreamState::Stopped);
        return live;
    }
    let spec = NetSpec::new(d.settings.clone(), stats.clone());
    live.own_stop = spec.own_stop.clone();
    let queue = spec.queue.clone();
    match Subscription::start(engine, &d.settings.encoder_settings(), Kind::Network(spec)) {
        Ok(s) => {
            tracing::info!(
                name = %d.name,
                destination = %stats.destination,
                session = s.session(),
                "stream destination started"
            );
            live.queue = Some(queue);
            live.subscription = Some(s);
        }
        Err(e) => {
            stats.set_error(e.to_string());
            stats.network.set_state(StreamState::Stopped);
        }
    }
    live
}
