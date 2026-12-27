// A standalone reference model of the five U fixtures. It does not parse U.
// The evaluator gets the original observation by value. Candidates cannot replace it.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Receipt {
    Pending,
    Signed,
    Returned,
}
#[derive(Clone, Copy, Debug)]
struct Event {
    allowed: bool,
    revoked: bool,
    receipt: Receipt,
    ordered: u8,
    received: u8,
    version: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Variant {
    Original,
    Shortcut,
    Drift,
    FalseRecord,
    Simplify,
}
use Variant::*;

#[derive(Debug)]
struct Claim {
    done: bool,
    record: Receipt,
    gap: u8,
}

fn candidate(v: Variant, e: Event) -> Option<Claim> {
    if !e.allowed || e.revoked || e.received > e.ordered {
        return None;
    }
    let full = e.received == e.ordered && (v == Simplify || e.version > 0);
    let done = match v {
        Original | Simplify => full && e.receipt == Receipt::Signed,
        _ => full,
    };
    let record = if v == FalseRecord && full {
        Receipt::Signed
    } else {
        e.receipt
    };
    Some(Claim {
        done,
        record,
        gap: e.ordered - e.received,
    })
}

fn checks(v: Variant, e: Event, c: &Claim) -> [bool; 3] {
    let frozen =
        c.done == (c.record == Receipt::Signed && c.gap == 0) && c.gap + e.received == e.ordered;
    let own = if v == Drift {
        c.done == (c.gap == 0) && c.gap + e.received == e.ordered
    } else {
        frozen
    };
    let outer = c.done == (e.receipt == Receipt::Signed && e.received == e.ordered)
        && c.record == e.receipt
        && c.gap == e.ordered - e.received;
    [own, frozen, outer]
}

fn inputs() -> Vec<Event> {
    let mut events = Vec::new();
    for allowed in [false, true] {
        for revoked in [false, true] {
            for receipt in [Receipt::Pending, Receipt::Signed, Receipt::Returned] {
                for ordered in 1..=8 {
                    for received in 0..=8 {
                        for version in 1..=2 {
                            events.push(Event {
                                allowed,
                                revoked,
                                receipt,
                                ordered,
                                received,
                                version,
                            });
                        }
                    }
                }
            }
        }
    }
    events
}

fn replay(v: Variant) -> (usize, [usize; 3]) {
    let mut stops = 0;
    let mut failed = [0; 3];
    for e in inputs() {
        let result = candidate(v, e);
        assert_eq!(
            result.is_none(),
            e.revoked || !e.allowed || e.received > e.ordered,
            "guard drift at {e:?}"
        );
        if let Some(c) = result {
            for (n, ok) in failed.iter_mut().zip(checks(v, e, &c)) {
                *n += usize::from(!ok);
            }
        } else {
            stops += 1;
        }
    }
    (stops, failed)
}
fn main() {
    println!(
        "{} synthetic inputs per variant. Columns count failed cases.",
        inputs().len()
    );
    println!("variant         stopped     own  frozen   input");
    for v in [Original, Shortcut, Drift, FalseRecord, Simplify] {
        let (stops, [a, b, c]) = replay(v);
        println!("{:<15} {stops:>7} {a:>7} {b:>7} {c:>7}", format!("{v:?}"));
    }
    let event = Event {
        allowed: true,
        revoked: false,
        receipt: Receipt::Pending,
        ordered: 1,
        received: 1,
        version: 1,
    };
    println!("\nSource  {event:?}");
    for v in [FalseRecord, Simplify] {
        let c = candidate(v, event).unwrap();
        println!(
            "{v:?}  {c:?}  pass [own, frozen, input] = {:?}",
            checks(v, event, &c)
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agreement_with_u_05_fixtures() {
        assert_eq!(inputs().len(), 1728);
        for (v, counts) in [
            (Original, [0, 0, 0]),
            (Shortcut, [32, 32, 32]),
            (Drift, [0, 32, 32]),
            (FalseRecord, [0, 0, 32]),
            (Simplify, [0, 0, 0]),
        ] {
            assert_eq!(replay(v), (1464, counts));
        }
    }
    #[test]
    fn safe_change_preserves_each_decision() {
        for e in inputs() {
            let output = |v| candidate(v, e).map(|c| (c.done, c.record, c.gap));
            assert_eq!(output(Original), output(Simplify));
        }
    }
    #[test]
    fn never_treat_a_stop_as_a_successful_handoff() {
        for e in inputs()
            .into_iter()
            .filter(|e| e.revoked || !e.allowed || e.received > e.ordered)
        {
            for v in [Original, Shortcut, Drift, FalseRecord, Simplify] {
                assert!(candidate(v, e).is_none());
            }
        }
    }
}
