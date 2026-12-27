//! One owner, two rules, one committed array. A new owner or snapshot
//! gets a fresh Session. This example never submits any external orders.
#![forbid(unsafe_code)]
use ulang::{parse, runtime::Frame, shared::Session, stream::Policy};

fn visit() -> Result<Vec<Frame>, String> {
    let programs = [
        parse(include_str!("全港调拨.u"))?,
        parse(include_str!("独立复点.u"))?,
    ];
    let mut s = Session::open(&programs, None, Policy::Auto, true)?;
    let events = [
        ("全港调拨", &[1, 0, 1, 2, 7, 5, 20, 1][..]),
        ("独立复点", &[1, 5][..]),
        ("全港调拨", &[1, 0, 1, 2, 9, 5, 19, 2][..]),
        ("独立复点", &[1, 5][..]),
        ("独立复点", &[0, 5][..]),
        ("全港调拨", &[1, 1, 1, 2, 1, 5, 20, 3][..]),
        ("独立复点", &[1, 5][..]),
    ];
    let mut rows = Vec::new();
    for (name, input) in events {
        let row = s.step(name, input)?;
        println!("{name}\t状态 {}\t{:?}", row.status, row.values);
        rows.push(row);
    }
    Ok(rows)
}

fn main() -> Result<(), String> {
    visit().map(|_| ())
}

#[test]
fn rollback_and_reauthorization_are_visible_to_the_second_program() {
    let frames = visit().unwrap();
    assert_eq!(frames[0].values, [20, 4, 32, 1]);
    assert_eq!(frames[1].values, [12, 0, 32]);
    assert_eq!(frames[2].status, 2);
    assert_eq!(frames[1], frames[3]);
    assert_eq!(frames[4].status, -1);
    assert_eq!(frames[5].status, -2);
    assert_eq!(frames[1], frames[6]);
    assert!(
        frames
            .iter()
            .filter(|r| r.status != 0)
            .all(|r| r.values.is_empty())
    );
}
