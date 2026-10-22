//! UI Automation calls run on a dedicated worker thread: a slow or hung target app can block
//! a UIA call much longer than its timeout says, and that must never block a capture.
//!
//! One worker at a time, started in the background (at warm-up and after a replacement), so
//! a request never waits for one to start: without a ready worker, UIA is skipped and the
//! capture uses the clipboard. Each request gets its own reply channel, so a late answer to
//! an abandoned request is simply dropped. A request that misses its deadline abandons the
//! worker (it exits once its stuck call returns) and puts the target process on a 60 s
//! cool-down, during which captures use the clipboard.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use crate::target_window::TargetWindow;
use crate::windows::uia_capture::{self, UiaSelection};

const DEADLINE: Duration = Duration::from_millis(400);
const COOL_DOWN: Duration = Duration::from_secs(60);

type Job = (TargetWindow, mpsc::Sender<UiaSelection>);

#[derive(Default)]
pub struct UiaWorkerPool {
    state: Arc<Mutex<PoolState>>,
}

#[derive(Default)]
struct PoolState {
    worker: Option<mpsc::Sender<Job>>,
    starting: bool,
    /// Target pid → when its UIA call missed the deadline.
    cool_down: HashMap<u32, Instant>,
}

impl UiaWorkerPool {
    /// Starts a worker in the background unless one is running or starting.
    pub fn warm_up(&self) {
        start_worker(&self.state);
    }

    /// Selection in `target` via UIA. `None` when UIA is unavailable for it right now
    /// (no ready worker, cool-down, missed deadline).
    pub fn read_selection(&self, target: &TargetWindow) -> Option<UiaSelection> {
        let worker = {
            let mut state = self.state.lock();
            state
                .cool_down
                .retain(|_, since| since.elapsed() < COOL_DOWN);
            if state.cool_down.contains_key(&target.pid) {
                return None;
            }
            state.worker.clone()
        };
        let Some(worker) = worker else {
            start_worker(&self.state);
            return None;
        };
        let (reply_tx, reply_rx) = mpsc::channel();
        if worker.send((target.clone(), reply_tx)).is_err() {
            self.replace_worker(None);
            return None;
        }
        match reply_rx.recv_timeout(DEADLINE) {
            Ok(selection) => Some(selection),
            Err(RecvTimeoutError::Timeout) => {
                tracing::warn!("UIA call missed its deadline; worker replaced, app on cool-down");
                self.replace_worker(Some(target.pid));
                None
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.replace_worker(None);
                None
            }
        }
    }

    fn replace_worker(&self, cool_down_pid: Option<u32>) {
        {
            let mut state = self.state.lock();
            state.worker = None;
            if let Some(pid) = cool_down_pid {
                state.cool_down.insert(pid, Instant::now());
            }
        }
        start_worker(&self.state);
    }
}

fn start_worker(state: &Arc<Mutex<PoolState>>) {
    {
        let mut state = state.lock();
        if state.worker.is_some() || state.starting {
            return;
        }
        state.starting = true;
    }
    let pool = Arc::clone(state);
    let spawned = std::thread::Builder::new()
        .name("uia-worker".into())
        .spawn(move || run_worker(&pool));
    if spawned.is_err() {
        state.lock().starting = false;
    }
}

fn run_worker(pool: &Mutex<PoolState>) {
    // SAFETY: initialises COM for this thread; balanced by CoUninitialize below.
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        tracing::warn!(error = %e, "UIA worker: COM init failed");
        pool.lock().starting = false;
        return;
    }
    match uia_capture::create_client() {
        Ok(automation) => {
            let (job_tx, jobs) = mpsc::channel::<Job>();
            {
                let mut state = pool.lock();
                state.worker = Some(job_tx);
                state.starting = false;
            }
            // Ends when the pool drops this worker's sender (replacement or shutdown).
            for (target, reply) in jobs {
                let _ = reply.send(uia_capture::read_selection(&automation, &target));
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "UIA client not created");
            pool.lock().starting = false;
        }
    }
    // SAFETY: matches the successful CoInitializeEx above; all COM objects are dropped.
    unsafe { CoUninitialize() };
}
