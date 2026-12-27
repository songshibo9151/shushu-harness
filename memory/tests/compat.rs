use serde_json::json;
use shushu_memory::contract::*;
#[test]
fn time_zones() {
    assert_eq!(epoch("1970-01-01T08:00:00+08:00"), Some(0));
    assert_eq!(epoch("1970-01-01"), Some(0));
    assert_eq!(epoch("1970-01-01T00:00:00.123456789Z"), Some(123456));
    assert_eq!(epoch("1969-12-31 23:59:59.999999Z"), Some(-1));
    for bad in [
        "2026-02-29",
        "2026-02-27T00:30:00+24:00",
        "2026-10-31T14:29:61Z",
        "bad",
    ] {
        assert_eq!(epoch(bad), None);
    }
}
#[test]
fn python_fingerprint_input() {
    let value = json!({"标签":["第一", "x:a,b", {"t":"\n"}],"A":null});
    assert_eq!(
        canonical(&value),
        "{\"A\": null, \"标签\": [\"第一\", \"x:a,b\", {\"t\": \"\\n\"}]}"
    );
}
