//! Bounded operations for the installed personal Harness. The caller owns files,
//! authorization, persistence and transport. No network, paths or credentials.
mod history;
mod scope;
mod transition;
use serde::Deserialize;
use std::{panic::catch_unwind, ptr, slice};
/// Typed duplicate-delivery checks. An available slot never grants permission.
pub use transition::{Choice, Phase as PriorPhase, Previous, Purpose, reserve};

const MAX_MESSAGE: usize = 16 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    ScopePage(scope::Scope),
    SelectTask {
        lane: transition::Lane,
        at: f64,
        rows: Vec<transition::Job>,
    },
    RecoverTask {
        successor: bool,
        attempts: u64,
    },
    Reserve {
        purpose: transition::Purpose,
        prior: Vec<transition::Previous>,
    },
    Settle {
        evidence: transition::Evidence,
        voice: bool,
        attempt: u32,
        ceiling: u32,
    },
    Quality {
        inputs: [history::Source; 3],
        sent: Vec<String>,
        limit: usize,
    },
    Observation {
        input: history::Source,
        observation_id: String,
    },
}

fn execute(bytes: &[u8]) -> Result<Vec<u8>, ()> {
    let op: Request = serde_json::from_slice(bytes).map_err(|_| ())?;
    match op {
        Request::ScopePage(q) => {
            serde_json::to_vec(&scope::page(q).map_err(|_| ())?).map_err(|_| ())
        }
        Request::SelectTask { lane, at, rows } => {
            serde_json::to_vec(&transition::select(lane, at, &rows)?).map_err(|_| ())
        }
        Request::RecoverTask {
            successor,
            attempts,
        } => serde_json::to_vec(transition::recover(successor, attempts)).map_err(|_| ()),
        Request::Reserve { purpose, prior } => {
            serde_json::to_vec(&transition::reserve(purpose, &prior)).map_err(|_| ())
        }
        Request::Settle {
            evidence,
            voice,
            attempt,
            ceiling,
        } => serde_json::to_vec(transition::settle(evidence, voice, attempt, ceiling))
            .map_err(|_| ()),
        Request::Quality {
            inputs,
            sent,
            limit,
        } => {
            let view = history::select(inputs, sent, limit).map_err(|_| ())?;
            serde_json::to_vec(&view).map_err(|_| ())
        }
        Request::Observation {
            input,
            observation_id,
        } => {
            let spans = history::observation(input, &observation_id).map_err(|_| ())?;
            serde_json::to_vec(&spans).map_err(|_| ())
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn shushu_harness_abi() -> u32 {
    1
}

/// Return byte count, -1 for invalid arguments, -2 for unsupported data, -3 on panic.
/// If the output buffer is too small, return the required byte count and write nothing.
///
/// # Safety
/// Caller must supply nonoverlapping, live buffers, with at least the stated capacity.
/// Source memory is immutable for the duration of this call. Keep input file
/// descriptors open until the result has been validated and consumed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shushu_harness_call(
    input: *const u8,
    length: usize,
    output: *mut u8,
    capacity: usize,
) -> isize {
    if input.is_null()
        || output.is_null()
        || !(1..=MAX_MESSAGE).contains(&length)
        || capacity > MAX_MESSAGE
    {
        return -1;
    }
    // SAFETY: The ABI contract guarantees a live immutable input of length bytes.
    let request = unsafe { slice::from_raw_parts(input, length) };
    match catch_unwind(|| execute(request)) {
        Ok(Ok(bytes)) if bytes.len() <= MAX_MESSAGE => {
            if bytes.len() <= capacity {
                // SAFETY: The checked capacity covers the returned byte count. The fresh
                // allocation is disjoint from both caller buffers.
                unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), output, bytes.len()) };
            }
            bytes.len() as isize
        }
        Ok(_) => -2,
        Err(_) => -3,
    }
}
