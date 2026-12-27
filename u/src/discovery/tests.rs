use super::*;
use driver::{Live, event};
use machine::Machine;

fn sample(term: &str, boolean: bool, m: usize) -> String {
    let tail = if boolean { " >= 需求" } else { "" };
    let test = if boolean {
        "允许提交"
    } else {
        "允许提交 && 结果 >= -999999999"
    };
    format!(
        r#"一体 验证
发心 "检查每次变更"
集合 值: 0..{m}
初值 0, 1, 2
输入 通过: 布尔
输入 撤回: 布尔
输入 修改: 布尔
输入 位置: 1..16777215
输入 新值: 0..{m}
输入 参数: 0..{m}
输入 需求: -100000..100000
输入 允许提交: 布尔
逐项 方程(x,k) = {term}
守 通过 否则 "拒绝"
守 !撤回 否则 "撤回"
变更 值[位置] = 新值 当 修改
行 结果 = 求和(方程(值,参数)){tail}
据 目标 = 需求
验 {test} 否则 "未通过"
例 真, 假, 真, 1, 2, 1, 2, 真
止
"#
    )
}
fn invent<'a>(p: &'a Problem<'a>) -> Checked<'a> {
    let (c, _) = search::invent(p, Default::default()).unwrap();
    let c = Candidate::decode(p, &c.encode(p)).unwrap();
    check::verify(p, c).unwrap()
}
fn rng(seed: &mut u64, max: usize) -> usize {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*seed >> 24) as usize) % max
}
#[test]
fn detects_hidden_cell_and_rank() {
    let src = sample("若(x == 253 && k == 197, 9000, x * k)", false, 255);
    let p = Problem::parse(&src).unwrap();
    let (c, trace) = search::invent(&p, Default::default()).unwrap();
    assert!(trace.contains("x=253, k=197"));
    let v = check::verify(&p, c).unwrap();
    assert_eq!(v.data.terms.len(), 2);
    assert_eq!(v.determinant, Some(-40841));
    assert_eq!(v.data.dot(253, 197), 9000);
}
#[test]
fn finds_low_rank_without_term_recipes() {
    for (term, rank) in [
        ("0", 0),
        ("4", 1),
        ("x+k", 2),
        ("(x-k)*(x-k)", 3),
        ("(2*x+1)*(k%3)-最大(x-9,0)*(k-3)", 2),
        ("若(x == 0, 0, 17 / x) * (k%3)", 1),
        ("若(x < 5, x * (k-5), 若(x < 9, k % 3, k*k))", 3),
        ("若(x == k && 假, 1/0, (x-k)*(x-k))", 3),
    ] {
        let s = sample(term, false, 31);
        let p = Problem::parse(&s).unwrap();
        let a = invent(&p);
        assert!(a.data.exact());
        assert_eq!(a.data.terms.len(), rank, "{term}");
        assert_eq!(a.data.minor.len(), rank, "{term}");
        assert_eq!(a.data.encode(&p), invent(&p).data.encode(&p));
    }
}
#[test]
fn rejects_high_rank_numeric_and_non_total_bodies() {
    for (term, word) in [
        ("最小(x,k)", "7 阶子式"),
        ("若(k==17,1/(x-21),0)", "x=21, k=17"),
        ("9223372036854775807", "会溢出"),
        ("若(x==3,9223372036854775807 + k,0)", "会溢出"),
        ("若(k==4,(-9223372036854775808) / -1,0)", "除法溢出"),
    ] {
        let s = sample(term, false, 31);
        let p = Problem::parse(&s).unwrap();
        let msg = search::invent(&p, Default::default()).unwrap_err();
        assert!(msg.contains(word), "{msg}");
    }
}
#[test]
fn no_confusion_with_legacy_min() {
    let s = sample("x+k", false, 31);
    assert!(crate::parse(&s).is_err());
    for bad in [
        s.replace("方程(值", "最小(值"),
        s.replace("方程(x,k)", "方程(x,x)"),
        s.replace("x+k", "x+参数"),
        s.replace("x+k", "x > k"),
        s.replace("参数: 0..", "参数: 1.."),
        s.replace("行 结果", "行 更多 = 求和(方程(值,参数))\n行 结果"),
        s.replace("0..31", "0..65535"),
        s.replace("方程(x,k) = x+k", "方程(x,k) = x+k\n逐项 另一(x,k) = 0"),
        s.replace("x+k", "行数(查行(1,\"a\"))"),
        s.replace("值,参数))", "值,参数)) + 10"),
    ] {
        assert!(Problem::parse(&bad).is_err(), "{bad}")
    }
}
#[test]
fn rejects_forgery_truncation_and_wrong_program() {
    let s = sample("x*k-3", false, 19);
    let p = Problem::parse(&s).unwrap();
    let proof = invent(&p);
    let bytes = proof.data.encode(&p);
    let changed = s.replace("x*k-3", "x*k+3");
    let same_length = Problem::parse(&changed).unwrap();
    assert!(Candidate::decode(&same_length, &bytes).is_err());
    for corruption in [
        bytes.replace("factors 2", "factors 999999999"),
        bytes.replace("end", "end end"),
        bytes.replace("grid 20", "grid 19"),
        bytes.replace("scale 1", "scale 0"),
        bytes.replace("scale 1", "scale -1"),
        bytes.replace("minor 2", "minor 0"),
        bytes.replace("end", ""),
        bytes.replace("B ", "B -9223372036854775808 "),
    ] {
        assert!(
            Candidate::decode(&p, &corruption)
                .and_then(|c| check::verify(&p, c))
                .is_err(),
            "{corruption}"
        );
    }
    let mut c = proof.data.clone();
    c.terms[0].b[13] += 1;
    let why = check::verify(&p, c).err().unwrap();
    assert!(why.contains("反例 x=13"));
    let mut c = proof.data.clone();
    c.terms[0].a[1] = i64::MIN;
    assert!(check::verify(&p, c).is_err());
    let mut c = proof.data.clone();
    c.minor[0] = c.minor[1];
    assert!(check::verify(&p, c).is_err());
    let mut c = proof.data.clone();
    c.minor[0] = (usize::MAX, 0);
    assert!(check::verify(&p, c).is_err());
    let mut c = proof.data;
    c.unseen[0][1] = i64::MAX;
    assert!(check::verify(&p, c).is_err());
}
#[test]
fn bound_proof_covers_entire_domain_regardless_of_focus() {
    let s = sample("最小(x,k)", true, 31);
    let p = Problem::parse(&s).unwrap();
    for depth in 1..=3 {
        let (c, _) = search::invent(
            &p,
            search::Options {
                focus: Some((1, 7)),
                depth: Some(depth),
            },
        )
        .unwrap();
        assert!(!c.exact());
        assert_eq!(c.terms.len(), depth);
        let good = check::verify(&p, c).unwrap();
        assert_eq!(good.determinant, Some(1));
        let mut wrong = good.data.clone();
        wrong.residual[31][0] += 1;
        assert!(check::verify(&p, wrong).is_err());
        let mut loose = good.data;
        loose.unseen[30][1] += 1;
        assert!(check::verify(&p, loose).is_err());
    }
}
#[test]
fn stateful_fuzz_against_independent_reference() {
    let mut seed = 1234567;
    for (term, boolean) in [
        ("(x-k)*(x-k)", false),
        ("x%5 - k*x", true),
        ("最小(x,k)", true),
        ("若(x>k, x-k, -k)", true),
    ] {
        let s = sample(term, boolean, 31);
        let p = Problem::parse(&s).unwrap();
        let proof = invent(&p);
        let mut expected: Vec<_> = (0..513).map(|_| rng(&mut seed, 32) as u16).collect();
        let mut live = Machine::new(
            Live {
                problem: &p,
                checked: Some(&proof),
            },
            expected.clone(),
        );
        for i in 0..900 {
            let at = rng(&mut seed, expected.len());
            let value = rng(&mut seed, 32) as u16;
            let k = rng(&mut seed, 32) as i64;
            let edit = i % 8 != 5;
            let auth = i % 31 != 1;
            let revoked = i % 23 == 1;
            let pass = i % 19 != 1;
            let mut after = expected.clone();
            if edit {
                after[at] = value
            }
            let sum = after
                .iter()
                .map(|&v| {
                    let x = i64::from(v);
                    match term {
                        "(x-k)*(x-k)" => (x - k) * (x - k),
                        "x%5 - k*x" => x % 5 - k * x,
                        "最小(x,k)" => x.min(k),
                        _ => {
                            if x > k {
                                x - k
                            } else {
                                -k
                            }
                        }
                    }
                })
                .sum::<i64>();
            let goal = match i % 5 {
                0 => sum - 1,
                1 => sum,
                2 => sum + 1,
                3 => 0,
                _ => sum / 5,
            };
            let row = [
                auth as i64,
                revoked as i64,
                edit as i64,
                at as i64 + 1,
                value as i64,
                k,
                goal,
                pass as i64,
            ];
            let got = event(&p, &mut live, &row).unwrap();
            let status = if !auth {
                -1
            } else if revoked {
                -2
            } else if !pass {
                1
            } else {
                0
            };
            assert_eq!(got.status, status);
            if status == 0 {
                expected = after;
                assert_eq!(
                    got.values,
                    [if boolean { i64::from(sum >= goal) } else { sum }, goal]
                );
            } else {
                assert!(got.values.is_empty())
            }
            assert_eq!(live.values(), expected);
        }
        let stale = live.values().to_vec();
        assert!(event(&p, &mut live, &[1, 0, 1, 999, 23, 7, 0, 1]).is_err());
        assert_eq!(live.values(), stale);
        assert_eq!(
            event(&p, &mut live, &[0, 1, 1, 999, 23, 7, 0, 1])
                .unwrap()
                .status,
            -1
        );
    }
}
#[test]
fn error_after_tentative_change_restores_original() {
    let s = sample("x*k", false, 15).replace("据 目标 = 需求", "据 目标 = 100 / 需求");
    let p = Problem::parse(&s).unwrap();
    let proof = invent(&p);
    let mut m = Machine::new(
        Live {
            problem: &p,
            checked: Some(&proof),
        },
        vec![3, 2],
    );
    assert!(event(&p, &mut m, &[1, 0, 1, 2, 9, 1, 0, 1]).is_err());
    assert_eq!(m.values(), [3, 2]);
    assert_eq!(
        event(&p, &mut m, &[1, 0, 0, 1, 0, 3, 10, 1])
            .unwrap()
            .values,
        [15, 10]
    );
}
#[test]
fn native_min_fallback_hits_histogram_and_reverts() {
    let s = include_str!("../../examples/保障判断.u")
        .replace("4095", "127")
        .replace("4096", "128")
        .replace("要求数量 > 0 || 可以供应", "要求数量 != 123");
    let p = Problem::parse(&s).unwrap();
    let proof = invent(&p);
    let mut base: Vec<u16> = (0..10000).map(|i| (i % 128) as u16).collect();
    let mut m = Machine::new(
        Live {
            problem: &p,
            checked: Some(&proof),
        },
        base.clone(),
    );
    for i in 0..512 {
        let k = (i % 129) as u16;
        let v = (i % 128) as u16;
        let at = (i * 57 + 19) % base.len();
        let before = base[at];
        base[at] = v;
        let amount = base.iter().map(|&x| i64::from(x.min(k))).sum::<i64>();
        let t = if i % 71 == 25 {
            123
        } else {
            amount + ((i % 3) as i64) - 1
        };
        let out = event(
            &p,
            &mut m,
            &[
                1,
                0,
                1,
                (at + 1) as i64,
                v as i64,
                k as i64,
                t,
                i as i64 + 1,
            ],
        )
        .unwrap();
        if t == 123 {
            assert_eq!(out.status, 1);
            base[at] = before
        } else {
            assert_eq!(out.values[0], i64::from(amount >= t))
        }
        assert_eq!(m.values(), base);
    }
    assert!(m.stats.index > 0 && m.stats.direct > 0 && m.stats.clears > 0);
}
