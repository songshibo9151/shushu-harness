use super::super::machine::Machine;
use super::*;
use std::collections::BTreeSet;
const TOY: &str = include_str!("../../../examples/三列推演.u");
const FOLLOW: &str = include_str!("../../../examples/随动总量.u");
const P5: &str = include_str!("../../../examples/五日单.u");
const P7: &str = include_str!("../../../examples/七日单.u");
const P11: &str = include_str!("../../../examples/轮值结算.u");
const MIN: &str = include_str!("../../../examples/保障判断.u");

fn proof_for(src: &str) -> String {
    let p = Problem::parse(src).unwrap();
    let c = discover(&p, &Grammar::default(), 3).unwrap().proof;
    c.proof.encode(&p)
}
fn next(seed: &mut u64) -> usize {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 19) as usize
}
#[test]
fn grammar_rejects_inconsistent_promises() {
    for new in [
        "复用 其他 回看 6 列",
        "复用 库存 回看 17 列",
        "复用 库存 回看 1 列",
        "复用 库存 回看 2 列 附件",
        "复用 库存 回看 2 列\n复用 库存 回看 3 列",
    ] {
        assert!(Problem::parse(&TOY.replace("复用 库存 回看 6 列", new)).is_err())
    }
    let ok = Problem::parse(TOY).unwrap();
    assert_eq!(proof::window(&ok), 6);
    assert!(ok.program.spec.revision.starts_with("u05-"))
}
#[test]
fn transfer_in_one_round_needs_learned_search_move() {
    let mut traces = vec![];
    for t in [P5, P7] {
        traces.push(
            discover(&Problem::parse(t).unwrap(), &Grammar::default(), 4)
                .unwrap()
                .route,
        );
    }
    let rules = Grammar::infer(&traces).unwrap();
    assert_eq!(rules.encode(), "U5-SEARCH-1\n-1 -1 -p\n");
    let p = Problem::parse(P11).unwrap();
    let blank = discover(&p, &Grammar::default(), 1).unwrap();
    assert!(blank.route.is_empty());
    let transfer = discover(&p, &Grammar::decode(&rules.encode()).unwrap(), 1).unwrap();
    assert_eq!(transfer.route, [-1, -1, -11]);
    assert_eq!(transfer.proof.proof.cells.len(), 486);
    assert_eq!(
        transfer.proof.proof.poly,
        discover(&p, &Grammar::default(), 4)
            .unwrap()
            .proof
            .proof
            .poly
    );
}
#[test]
fn search_language_is_bounded_and_never_authority() {
    for body in [
        "",
        "-0 -2",
        "-1",
        "-p -q",
        "-17 -1",
        "-128 -1",
        "-p -p -p -p -p -p",
        "-1 -1\n-1 -1",
    ] {
        assert!(Grammar::decode(&format!("U5-SEARCH-1\n{body}\n")).is_err());
    }
    let bait = Grammar::decode("U5-SEARCH-1\n+1 +2 +p\n").unwrap();
    let p = Problem::parse(TOY).unwrap();
    let found = discover(&p, &bait, 1).unwrap();
    assert_eq!(found.proof.proof.poly, [1]);
}
#[test]
fn checker_sees_zeros_limits_and_source() {
    let doc = proof_for(TOY);
    assert!(recheck(TOY, &doc, &[]).is_ok());
    assert!(recheck(&TOY.replace("三列推演", "反例推演"), &doc, &[]).is_err());
    for changed in [
        doc.replacen("at 2 1 -1", "at 2 0 -1", 1),
        doc.replacen("1 -2 1", "1 -3 1", 1),
        doc.replace("mask 1", "mask 0"),
        doc.replace("mask 1", "mask -9223372036854775808"),
        doc.replace("size 64 64 6 1", "size 64 64 6 0"),
        doc.replace("size 64 64 6 1", "size 64 64 6 1\nmask 1"),
        doc.replace("at 3 2 -1\n", "").replace("end 62", "end 61"),
        doc.replace("at 3 2 -1", "at 3 2 -1 5 4")
            .replace("end 62", "end 63"),
        doc.replace("at 3 2 -1", "at 3 2 -1 2 -1"),
        doc.clone() + "\n",
    ] {
        assert_ne!(doc, changed);
        assert!(recheck(TOY, &changed, &[]).is_err())
    }
}
#[test]
fn sparse_refusal_preserves_scalar_semantics() {
    let t = TOY.replace("最小(x,k)", "(1 + k * x) % (1 + x + k)");
    let p = Problem::parse(&t).unwrap();
    let found = discover(&p, &Grammar::default(), 2).unwrap();
    assert!(found.route.is_empty());
    assert!(found.proof.proof.cells.is_empty())
}
#[test]
fn undefined_or_unsafe_scalar_is_not_licensed() {
    for expr in [
        "若(x == 61 && k == 31, k / 0, 最小(x,k))",
        "549755846657",
        "9223372036854775807 + k",
        "-9223372036854775807",
    ] {
        let t = TOY.replace("最小(x,k)", expr);
        assert!(
            Problem::parse(&t)
                .and_then(|p| discover(&p, &Grammar::default(), 3).map(|_| ()))
                .is_err()
        );
    }
}
#[test]
fn unequal_steps_are_computed_instead_of_assuming_equal_spacing() {
    let p = [1, -2, 1];
    let fresh = law::invent(&p, 64, 6, &[-2, -5]).unwrap();
    assert_eq!(fresh.encode(), "L5|3|-5:2,-2:-5|-3:2,-2:4,-1:6,0:3");
    let check = |line: &str| law::Law::parse(line, &p, 64, 6);
    assert_eq!(check(&fresh.encode()).unwrap(), fresh);
    for bad in [
        fresh.encode().replace("L5|3", "L5|0"),
        fresh.encode().replace("L5|3", "L5|2"),
        fresh.encode().replace("0:3", "0:5"),
        fresh.encode().replace("-2:-5", "-2:-4"),
        fresh.encode().replace("-2:-5", "-5:-5"),
        fresh.encode().replace("-2:-5", "0:-5"),
        fresh.encode().replace("-1:6", "-96:6"),
        fresh.encode().replace("-5:2", "2147483647:2"),
        fresh.encode().replace("-5:2", "-5:-9223372036854775808"),
        fresh.encode() + "|",
    ] {
        assert!(check(&bad).is_err())
    }
    assert!(!fresh.valid(&p, 5, 6));
    assert!(!fresh.valid(&p, 64, 1));
}
#[test]
fn arbitrary_left_right_residuals_agree_independently() {
    let mut seed = 333u64;
    let mut solved = 0;
    for steps in [
        vec![-1],
        vec![-1, -1],
        vec![-1, -1, -1],
        vec![-2, 3, -1],
        vec![1, 2, 1],
        vec![-1, -1, -7],
    ] {
        let p = search::expand(&steps).unwrap();
        for _ in 0..90 {
            let mut pos = BTreeSet::new();
            while pos.len() < 14 {
                let t = (next(&mut seed) % 63) as i32 - 31;
                if t != 0 {
                    pos.insert(t);
                }
            }
            let list: Vec<_> = pos.into_iter().collect();
            if let Some(l) = law::invent(&p, 256, 16, &list) {
                solved += 1;
                let data: Vec<_> = (0..256)
                    .map(|_| (next(&mut seed) % 199) as i64 - 99)
                    .collect();
                let at = |d: i32| i128::from(data[(112 + d) as usize]);
                let mut numerator = 0i128;
                for (d, c) in l.rhs {
                    for (j, &factor) in p.iter().enumerate() {
                        numerator += i128::from(c) * i128::from(factor) * at(d - j as i32);
                    }
                }
                for (d, c) in l.terms {
                    assert!(list.contains(&d));
                    numerator -= i128::from(c) * at(d);
                }
                assert_eq!(numerator, i128::from(l.den) * at(0));
            }
        }
    }
    assert!(solved > 380)
}

fn compare(src: &str, n: usize, steps: usize, seed: u64) -> engine::Stats {
    let p = Problem::parse(src).unwrap();
    let c = discover(&p, &Grammar::default(), 3).unwrap().proof;
    let mut g = seed;
    let init: Vec<_> = (0..n).map(|_| (next(&mut g) % p.nx) as u16).collect();
    let mut live = Engine::new(Interpreted { p: &p, cert: &c }, init.clone());
    let mut mirror = Machine::new(
        driver::Live {
            problem: &p,
            checked: None,
        },
        init,
    );
    for i in 0..steps {
        let k = match i % 160 {
            j @ 0..=48 => 2 * j % p.nk,
            49..=77 => 15 % p.nk,
            _ => next(&mut g) % p.nk,
        };
        let row = [
            i64::from(i % 233 != 232),
            i64::from(i % 307 == 306),
            i64::from(i % 5 != 2),
            1 + (next(&mut g) % n) as i64,
            (next(&mut g) % p.nx) as i64,
            k as i64,
            (next(&mut g) % (n * (k + 1) + 1)) as i64,
            i as i64 + 1,
        ];
        let a = driver::event(&p, &mut live, &row);
        let b = driver::event(&p, &mut mirror, &row);
        assert_eq!(a, b, "{src:?} {i}");
        assert_eq!(live.values(), mirror.values());
        if a.unwrap().status != 0 {
            assert_eq!(live.last.route, "清除");
        }
    }
    live.stats
}
#[test]
fn arbitrary_rules_rejections_and_negative_answers() {
    for expr in [
        "最小(x,k)",
        "(x-k)*(x-k) + x%3",
        "(x*x+k*k+1)%(1+x+k)",
        "若(x==k, -1, x-k)",
        "若(k%5==0,3*x,x) + 最大(0,k-x)",
        "0",
    ] {
        let mut source = TOY.replace("最小(x,k)", expr);
        source = source.replace("应付 >= 0", "应付 >= -1000000 && 批次 % 139 != 0");
        for n in [1, 11, 31, 99] {
            compare(&source, n, 340, 81409);
        }
    }
}
#[test]
fn live_periodic_rules_cover_jump_reuse_and_revoke() {
    let s = compare(P11, 73, 950, 31419);
    assert!(s.used > 25 && s.clears >= 5 && s.hits > 40 && s.fits_ok > 0 && s.repairs > 0);
}
fn stress_map(window: usize) -> engine::Stats {
    let src = FOLLOW.replace("回看 16 列", &format!("回看 {window} 列"));
    let p = Problem::parse(&src).unwrap();
    let c = discover(&p, &Grammar::default(), 2).unwrap().proof;
    let mut state = Engine::new(Interpreted { p: &p, cert: &c }, (0..256).collect());
    let mut path = BTreeSet::new();
    for i in 0..200i64 {
        let k = (68 * i + i / 4) % 256;
        let x = [1, 0, 1, 1, (i + 21) % 256, k, 0, 1];
        let reply = driver::event(&p, &mut state, &x).unwrap();
        path.insert(state.last.route);
        assert_eq!(
            reply.values[0],
            state
                .values()
                .iter()
                .map(|v| i64::from(*v).min(k))
                .sum::<i64>()
        );
    }
    eprintln!("window {window} {path:?} {:?}", state.stats);
    state.stats
}
#[test]
fn unseen_jump_turns_into_map_and_expires() {
    // The last two columns are always >48 away. No translated law can
    // hide a stale table. A wide window also exercises the mixed path.
    let narrow = stress_map(2);
    let wide = stress_map(16);
    assert!(narrow.maps >= 2 && narrow.lookups > 5);
    assert!(wide.used > 0 && wide.maps > 0 && wide.lookups > 0);
}
#[test]
fn stale_witness_never_survives_65_edits() {
    let p = Problem::parse(TOY).unwrap();
    let c = discover(&p, &Grammar::default(), 2).unwrap().proof;
    let mut m = Engine::new(Interpreted { p: &p, cert: &c }, vec![0; 128]);
    for i in 0..=67i64 {
        let k = if i == 0 || i >= 66 { 40 } else { 1 };
        let got = driver::event(&p, &mut m, &[1, 0, 1, i + 1, 50, k, 1, 1]).unwrap();
        assert_eq!(got.values[0], (i + 1) * k);
        if i == 66 {
            assert_ne!(m.last.route, "同列")
        }
    }
}
#[test]
fn failed_edit_rolls_back_and_forgets_unreleased_state() {
    let src = TOY.replace("应付 >= 0", "批次 != 4");
    let p = Problem::parse(&src).unwrap();
    let c = discover(&p, &Grammar::default(), 2).unwrap().proof;
    let mut m = Engine::new(Interpreted { p: &p, cert: &c }, vec![8; 129]);
    for i in 1..=7 {
        let row = [
            i64::from(i != 6),
            0,
            1,
            if i == 6 { 9999 } else { 2 },
            i,
            i + 12,
            0,
            i,
        ];
        let got = driver::event(&p, &mut m, &row).unwrap();
        if i == 4 || i == 6 {
            assert_ne!(got.status, 0);
            assert!(got.values.is_empty());
            assert_eq!(m.trace(i as usize), format!("路径 {i} 清除"));
            assert_eq!(i - 1, i64::from(m.values()[1]))
        }
        if i == 5 || i == 7 {
            assert_eq!(m.last.route, "按频数")
        }
    }
    assert!(driver::event(&p, &mut m, &[1, 0, 1, 9999, 1, 2, 1, 11]).is_err());
    assert_eq!(m.last.route, "清除");
}
#[test]
fn prefix_any_partial_read_and_all_comparators() {
    let mut seed = 55761;
    for max in [1, 6, 64, 127, 4095, 65535] {
        for n in [1, 2, 17, 129, 2112] {
            let mut pref = bounds::Prefix::default();
            let mut reads = 0;
            let mut data: Vec<_> = (0..n)
                .map(|_| (next(&mut seed) % (max as usize + 1)) as u16)
                .collect();
            for i in 0..80 {
                let pos = next(&mut seed) % n;
                let val = (next(&mut seed) % (max as usize + 1)) as u16;
                pref.update(pos, data[pos], val);
                data[pos] = val;
                let k = (1 + next(&mut seed) % max as usize) as u16;
                let sum = data.iter().map(|x| i64::from(k.min(*x))).sum::<i64>();
                let t = (sum + i % 5 - 2).clamp(1, i64::from(k) * n as i64);
                if let Some(answer) = pref.prove(&data, max, k, t, &mut reads) {
                    assert_eq!(answer, sum >= t)
                }
                assert_eq!(
                    pref.mass,
                    data[..pref.seen]
                        .iter()
                        .map(|x| i64::from(pref.q.min(*x)))
                        .sum::<i64>()
                );
            }
        }
    }
}
#[test]
fn clipped_witness_rounds_and_index_preserve_comparison() {
    let src = MIN.replace("4095", "127").replace("4096", "128");
    let s = compare(&src, 553, 900, 98711);
    assert!(s.bounds > 0 && s.clears > 0 && s.bins > 0);
}
#[test]
fn reduction_at_exact_machine_boundaries() {
    for len in [1022, 1023, 1024, 65535, 65536, 65537, 131072] {
        for q in [1, 63, 64, 65, 4095, 65535] {
            let a = vec![u16::MAX; len];
            assert_eq!(bounds::Prefix::sum(&a, q), i64::from(q) * len as i64)
        }
    }
}

fn widened(expr: &str) -> String {
    TOY.replace("0..63", "0..511").replace("最小(x,k)", expr)
}
#[test]
fn infer_shifted_and_weighted_prefix_from_residual() {
    for (expr, shift, gain) in [
        ("最小(x,k)", 0, -1),
        ("最大(x+17,k) * (x % 4 + 1) + k*x", 17, 1),
        ("最小(x,k+9) * (x % 3 + 1) * 2 + 5", -9, -2),
        ("最大(0,k-x-4)", 4, 1),
    ] {
        let source = widened(expr);
        let p = Problem::parse(&source).unwrap();
        let f = discover(&p, &Grammar::default(), 2).unwrap();
        let plan = f.proof.proof.lift.unwrap();
        assert_eq!((plan.shift, plan.gain), (shift, gain));
        assert!(plan.rank <= 3);
        let stats = compare(&source, 231, 451, 31299);
        assert!(stats.indexed > 400 && stats.trees >= 3 && stats.clears >= 2);
    }
}
#[test]
fn prefix_encoding_refuses_bad_coefficients_and_range() {
    let source = widened("最小(x,k)");
    let p = Problem::parse(&source).unwrap();
    let cert = proof_for(&source);
    for corrupt in [
        cert.replace("lift 0 1 -1 1", "lift 2 1 -1 1"),
        cert.replace("lift 0 1 -1 1", "lift 0 0 -1 1"),
        cert.replace("lift 0 1 -1 1", "lift 0 -9223372036854775808 -1 1"),
        cert.replace("lift 0 1 -1 1", "lift 0 1 0 1"),
        cert.replace("lift 0 1 -1 1", "lift 0 1 -1 2147483647"),
        cert.replace("lift 0 1 -1 1", "lift 0 1 -1 7"),
        cert.replace("\nw 1 1", "\nw 1 2"),
        cert.replace("\nw 1 1", "\nw 1 65535"),
        cert.replace("\nb 1 1", "\nb 1 2"),
        cert.replace("\na 0 1", "\na 0 2"),
        cert.replace("\na 0 1", "\na 0 9223372036854775807"),
    ] {
        assert_ne!(cert, corrupt);
        assert!(proof::check(&p, &corrupt).is_err());
    }
    let mut q = Proof::decode(&p, &cert).unwrap();
    let l = q.lift.as_mut().unwrap();
    l.weights[511] = 65535;
    assert!(l.prepare(512, 512).unwrap_err().contains("无损"));
}
#[test]
fn signed_weights_do_not_use_unsigned_packing() {
    let src = widened("最小(x,k)*(x%3-1)+1000");
    let p = Problem::parse(&src).unwrap();
    let c = discover(&p, &Grammar::default(), 2).unwrap();
    assert!(c.proof.proof.lift.is_none());
    let s = compare(&src, 193, 310, 6645);
    assert_eq!(s.indexed, 0);
    assert!(s.used > 2);
}

#[test]
fn observed_support_survives_edits_without_trusting_a_forecast() {
    let mut seed = 189047;
    for mode in [0, 1, 2, 3, 4] {
        let mut data: Vec<u16> = (0..66017)
            .map(|i| match mode {
                0 => 65535,
                1 => 0,
                2 => {
                    if i % 31 != 0 {
                        0
                    } else {
                        136
                    }
                }
                3 => {
                    if i < 2048 {
                        0
                    } else {
                        65000
                    }
                }
                _ => next(&mut seed) as u16,
            })
            .collect();
        let mut e = bounds::Envelope::default();
        for i in 0..48 {
            let idx = next(&mut seed) % data.len();
            let next_value = next(&mut seed) as u16;
            e.update(data[idx], next_value);
            data[idx] = next_value;
            let k = match i % 6 {
                0 => 1,
                1 => 65535,
                2 => 23,
                _ => (next(&mut seed) as u16).max(1),
            };
            let exact = data.iter().map(|&x| i64::from(k.min(x))).sum::<i64>();
            if i % 7 == 0 {
                let mut reads = 0;
                let q = bounds::Envelope::choose(&data, k, exact.max(1), 65535, &mut reads);
                e.add(&data, q);
            } else if i % 6 == 2 {
                e.add(&data, Some(1))
            } else if i % 6 == 3 {
                e.add(&data, None)
            }
            for t in [
                exact,
                exact + 1,
                exact - 1,
                0,
                1,
                i64::from(k) * data.len() as i64,
            ] {
                if let Some(yes) = e.prove(k.into(), t) {
                    assert_eq!(yes, exact >= t)
                }
            }
            if i % 3 == 1 {
                e.add(&data, Some(k));
                assert_eq!(e.prove(k.into(), exact), Some(true));
                assert_eq!(e.prove(k.into(), exact + 1), Some(false));
            }
        }
    }
}
#[test]
fn close_bound_adapts_to_fresh_data_and_rebuilds() {
    let src = MIN.replace("4095", "511").replace("4096", "512");
    let s = compare(&src, 5040, 481, 981442);
    assert!(s.trees >= 1 && s.indexed > 1 && s.clears >= 2);
}

#[test]
fn accelerated_interpolation_matches_elimination() {
    let mut seed = 104917;
    for dir in [-1, 1] {
        for d in 1..=6 {
            let poly = search::expand(&vec![dir; d]).unwrap();
            for _ in 0..35 {
                let mut offsets = vec![];
                while offsets.len() < d {
                    let x = (next(&mut seed) % 35) as i32 - 17;
                    if x != 0 && !offsets.contains(&x) {
                        offsets.push(x)
                    }
                }
                let a = law::interpolate(&poly, &offsets).unwrap();
                let b = law::relation(&poly, &offsets).unwrap();
                assert_eq!(a, b);
            }
        }
    }
}

#[test]
fn compact_sequential_and_synthesis_modes_exchange_the_same_information() {
    let source = include_str!("../../../examples/临时调拨.u");
    let p = Problem::parse(source).unwrap();
    let mut logs = Vec::new();
    for index in [true, false] {
        let c = plan_for(&p, &Grammar::default(), 2, index).unwrap().proof;
        let base = p.program.spec.series.as_ref().unwrap().initial.clone();
        let mut m = Engine::new(Interpreted { p: &p, cert: &c }, base);
        let mut all = Vec::new();
        for row in &p.program.spec.examples {
            all.push((driver::event(&p, &mut m, row).unwrap(), m.values().to_vec()));
        }
        assert_eq!(m.stats.clears, 2);
        if index {
            assert_eq!(m.stats.scans, 69);
            assert_eq!(m.stats.used, 0)
        } else {
            assert!(
                m.stats.used > 25 && m.stats.maps > 0 && m.stats.lookups > 0 && m.stats.hits > 0
            )
        }
        logs.push(all)
    }
    assert_eq!(logs[0], logs[1]);
    assert_eq!(logs[0][2].0.values[0], 437);
}

#[test]
fn alternatives_must_span_distinct_sources() {
    let a = vec![vec![-1, -5], vec![-1, -7]];
    assert!(Grammar::portfolio(std::slice::from_ref(&a)).is_err());
    assert!(Grammar::portfolio(&[a.clone(), Vec::new()]).is_err());
    assert!(Grammar::portfolio(&[vec![vec![-1, -5]], vec![vec![-2, -7]]]).is_err());
    let b = vec![vec![-1, -11], vec![-1, 11]];
    let g = Grammar::portfolio(&[a.clone(), b.clone()]).unwrap();
    assert_eq!(g.encode(), Grammar::portfolio(&[b, a]).unwrap().encode());
    assert_eq!(g.encode(), "U5-SEARCH-1\n-1 -p\n")
}

#[test]
fn coupled_offsets_preserve_distance_and_order_bounds() {
    let g = Grammar::default();
    let r = g.extend_from(&[-1, -3, -6], &[-1, -7, -10]).unwrap();
    let doc = "U5-SEARCH-2\n-1 -p -(p+3)\n";
    assert_eq!(r.encode(), doc);
    assert_eq!(Grammar::decode(doc).unwrap().encode(), doc);
    assert!(g.extend_from(&[-1, -3, -6], &[-1, -7, -11]).is_none());
    assert!(g.extend_from(&[-1, -3, -6], &[-1, -7, 10]).is_none());
    assert!(g.extend_from(&[-1, -3, -6], &[-1, -7]).is_none());
    for text in [
        "-1 -p -(p+16)",
        "-1 -p -(p+0)",
        "-1 -(p+4)",
        "-1 -p -(p+-3)",
        "-1 -p -(p+255)",
    ] {
        assert!(Grammar::decode(&format!("U5-SEARCH-2\n{text}\n")).is_err());
    }
    assert!(Grammar::decode("U5-SEARCH-1\n-1 -p -(p+1)\n").is_err());
    let p = Problem::parse(P11).unwrap();
    let s = search::search(&Grid::build(&p).unwrap(), &r, 1).unwrap();
    for t in &s.results {
        assert!(t.steps.iter().all(|v| v.unsigned_abs() <= 16) && t.mask.len() <= 33);
    }
    assert!(s.results.iter().any(|t| t.steps == [-1, -13, -16]));
    assert!(s.results.iter().all(|t| t.steps != [-1, -14, -17]));
}

#[test]
fn secant_can_decide_when_both_anchors_alone_are_inconclusive() {
    let a = [2u16, 10];
    let mut e = bounds::Envelope::default();
    e.add(&a, Some(2));
    assert_eq!(e.prove(6, 8), None);
    e.add(&a, Some(10));
    assert_eq!(e.prove(6, 8), Some(true));
    assert!(e.secant());
    assert_eq!(e.prove(6, 9), Some(false));
    e.update(10, 3);
    assert_ne!(e.prove(6, 8), Some(true));
}
#[test]
fn repeated_input_uses_split_buckets_then_switches_after_revoke() {
    let p = Problem::parse(TOY).unwrap();
    let cert = discover(&p, &Grammar::default(), 2).unwrap().proof;
    for n in [8191usize, 8192, 8193, 8194, 8195, 16385] {
        for hot in [false, true] {
            let a: Vec<_> = (0..n)
                .map(|j| if hot && j < 256 { 7 } else { (j % 64) as u16 })
                .collect();
            let mut m = Engine::new(Interpreted { p: &p, cert: &cert }, a.clone());
            for k in [0, 1, 17, 19, 23, 7, 5, 27, 20, 63] {
                assert_eq!(
                    m.fold(k, None),
                    Ok(a.iter().map(|&x| i64::from(x.min(k))).sum())
                );
            }
            assert_eq!(m.stats.split, u64::from(hot && n >= 8192));
            for i in 0..256 {
                m.propose(i + 1, i % 64, 63).unwrap();
                m.finish(true)
            }
            m.finish(false);
            let exact = m.values().iter().map(|&x| i64::from(x.min(28))).sum();
            assert_eq!(m.fold(28, None), Ok(exact));
            assert_eq!(m.stats.split, u64::from(hot && n >= 8192));
            assert_eq!(m.stats.bins, 2);
        }
    }
}
