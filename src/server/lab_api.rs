//! Lab endpoints: single trials, and sweeps as background jobs.

use super::{AppState, lock};
use crate::lab::{self, LabInput, LabParams, SweepParam, SweepPoint, SweepReport};
use crate::{Error, Result};
use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The lab sweeps started since launch and not yet deleted, by id.
#[derive(Debug, Default)]
pub(super) struct Jobs {
    last_id: u64,
    jobs: HashMap<u64, Arc<Job>>,
}

#[derive(Debug)]
struct Job {
    total: u32,
    cancel: AtomicBool,
    points: Mutex<Vec<SweepPoint>>,
    /// How the sweep ended, or `None` while it runs.
    end: Mutex<Option<Result<()>>>,
}

fn no_job() -> Error {
    Error::NotFound("this sweep".into())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| Error::Io(std::io::Error::other("the lab run failed")))?
}

pub(super) async fn run(Json(p): Json<LabParams>) -> Result<Json<lab::LabReport>> {
    blocking(move || lab::run(&p)).await.map(Json)
}

#[derive(Debug, Deserialize)]
pub(super) struct EncodeRequest {
    input: LabInput,
    version: Option<u8>,
    ecc: String,
}

pub(super) async fn encode(Json(r): Json<EncodeRequest>) -> Result<Json<lab::EncodeReport>> {
    blocking(move || lab::encode(&r.input, r.version, &r.ecc))
        .await
        .map(Json)
}

#[derive(Debug, Deserialize)]
pub(super) struct SweepRequest {
    params: LabParams,
    param: SweepParam,
    range: (f64, f64),
    steps: u32,
    trials: u32,
}

pub(super) async fn start_sweep(
    State(s): State<AppState>,
    Json(mut r): Json<SweepRequest>,
) -> Json<Value> {
    r.steps = r.steps.clamp(1, lab::MAX_SWEEP_STEPS);
    let job = Arc::new(Job {
        total: r.steps,
        cancel: AtomicBool::new(false),
        points: Mutex::default(),
        end: Mutex::default(),
    });
    let id = {
        let mut jobs = lock(&s.jobs);
        jobs.last_id += 1;
        let id = jobs.last_id;
        jobs.jobs.insert(id, job.clone());
        id
    };
    tokio::spawn(async move {
        let worker = job.clone();
        let end = blocking(move || {
            let progress = |p: &SweepPoint| lock(&worker.points).push(p.clone());
            lab::sweep(
                &r.params,
                r.param,
                r.range,
                r.steps,
                r.trials,
                &progress,
                &worker.cancel,
            )
            .map(|_| ())
        })
        .await;
        *lock(&job.end) = Some(end);
    });
    Json(json!({ "id": id }))
}

/// The points so far. A sweep that failed reports its error once and is
/// forgotten.
pub(super) async fn sweep_status(
    State(s): State<AppState>,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let job = lock(&s.jobs).jobs.get(&id).cloned().ok_or_else(no_job)?;
    let done = {
        let mut end = lock(&job.end);
        if let Some(Err(e)) = end.take_if(|e| e.is_err()) {
            lock(&s.jobs).jobs.remove(&id);
            return Err(e);
        }
        end.is_some()
    };
    Ok(Json(json!({
        "done": done,
        "total": job.total,
        "points": *lock(&job.points),
    })))
}

/// Stops the sweep if it still runs, forgets it, and returns the points it
/// finished.
pub(super) async fn delete_sweep(
    State(s): State<AppState>,
    Path(id): Path<u64>,
) -> Result<Json<SweepReport>> {
    let job = lock(&s.jobs).jobs.remove(&id).ok_or_else(no_job)?;
    job.cancel.store(true, Ordering::Relaxed);
    let points = lock(&job.points).clone();
    Ok(Json(SweepReport {
        cancelled: points.len() < job.total as usize,
        points,
    }))
}
