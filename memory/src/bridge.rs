//! Private, in-process ABI. No sockets, server or user-callable MCP command.
//! Trusted host constructs the envelope AFTER resolving identity/session & paths.
//! No JSON field can activate a production writer in a rehearsal build.
use crate::{Scope, contract::*, intent, store::Store};
use serde_json::{Value as V, json};
use std::{
    ffi::{CString, c_char},
    path::Path,
};
fn required<'a>(r: &'a V, key: &str) -> Result<&'a str> {
    r[key].as_str().ok_or("expected text")
}
fn execute(r: &V) -> Result<V> {
    if r["abi"] != 1 {
        return Err("abi mismatch");
    }
    let op = required(r, "op")?;
    let args = &r["arguments"];
    match op {
        "calendar" => return crate::calendar::scope(args),
        "window" => return crate::calendar::window(args),
        "plan" => return crate::dispatch::route(args),
        "rank" => return crate::dispatch::rank(args),
        "intent" => return Ok(json!(intent::intent(required(args, "query")?))),
        "revision" => return Ok(json!(revision(args))),
        _ => (),
    }
    let root = Path::new(required(r, "root")?);
    let db = match required(r, "mode")? {
        "rehearsal" => Store::sandbox(root)?,
        "readonly" => Store::read_only(root)?,
        _ => return Err("mode disabled"),
    };
    let limit = || {
        args["limit"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("invalid limit")
    };
    match op {
        "receipt" => {
            db.receipt(&args["record"])?;
            Ok(V::Bool(true))
        }
        "eligible" => Ok(V::Bool(
            db.eligible(args["rows"].as_array().ok_or("rows required")?)?,
        )),
        "pick" => {
            let result = crate::dispatch::pick(args)?;
            if let Some(idx) = result.as_u64()
                && !db.eligible(std::slice::from_ref(&args["rows"][idx as usize]))?
            {
                return Ok(V::Null);
            }
            Ok(result)
        }
        "domain_list" => Ok(V::Array(db.domain_locked(required(args, "domain")?)?)),
        "feedback_counts" => db.votes(),
        "annotate" => db.annotate(args),
        "retrieval_event" => db.retrieval(required(args, "retrieval_id")?),
        "domain_append" => {
            db.domain_append_locked(args)?;
            Ok(V::Bool(true))
        }
        "context" => {
            let scope: Scope =
                serde_json::from_value(args["scope"].clone()).map_err(|_| "missing scope")?;
            Ok(V::Array(db.context(
                scope,
                required(args, "query")?,
                limit()?,
            )?))
        }
        "list" => Ok(V::Array(db.list(required(args, "status")?, limit()?)?)),
        "propose" => db.propose(
            &args["payload"],
            required(args, "actor")?,
            required(args, "timestamp")?,
        ),
        "review" => {
            if args["owner_verified"] != true {
                return Err("owner not verified");
            }
            db.review(
                &args["command"],
                required(args, "actor")?,
                required(args, "timestamp")?,
            )
        }
        _ => Err("unknown operation"),
    }
}
fn response(data: &[u8]) -> V {
    match serde_json::from_slice::<V>(data)
        .map_err(|_| "request schema")
        .and_then(|r| execute(&r))
    {
        Ok(result) => json!({"abi":1,"result":result}),
        Err(e) => json!({"abi":1,"error":e}),
    }
}
/// # Safety
/// Input is valid for len bytes until return. Caller releases exactly once with shushu_free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shushu_call(bytes: *const u8, len: usize) -> *mut c_char {
    if bytes.is_null() || len > 16 * 1024 * 1024 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(|| {
        // SAFETY: borrowed only for this call under the ABI contract above.
        let data = unsafe { std::slice::from_raw_parts(bytes, len) };
        CString::new(response(data).to_string()).map_or(std::ptr::null_mut(), CString::into_raw)
    })
    .unwrap_or(std::ptr::null_mut())
}
/// # Safety
/// p must be a live, unmodified string returned by shushu_call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shushu_free(p: *mut c_char) {
    if !p.is_null() {
        // SAFETY: ownership is transferred back by this ABI.
        drop(unsafe { CString::from_raw(p) });
    }
}
