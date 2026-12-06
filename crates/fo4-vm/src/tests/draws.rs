//! The declared random source (`invstore::draw`, `--item-leveled-seed`,
//! `--effect-addiction-seed`): a test aid that must give fair, reproducible
//! draws. Picks `% n` for n = 2, 3, 4, 7 and 10, over consecutive draw
//! numbers and over consecutive seeds, each at the level 0.001:
//!
//! - uniform: chi-square of the n counts, n - 1 degrees of freedom;
//! - independent of the pick before: chi-square of non-overlapping pairs of
//!   consecutive picks, n * n - 1 degrees of freedom;
//! - for n = 2, the Wald-Wolfowitz runs test: |z| below 3.291.
//!
//! The source before `seeded-draws` (FNV-1a alone, `draw_unmixed`) fails
//! them over consecutive draw numbers for every n: its lowest bit is the
//! parity of the input bytes, so the pick between two entries alternated
//! with the draw's number, and its low bits depend only on the inputs' low
//! bits. Its counts are uniform: alternation is balanced, which is why
//! uniformity alone did not catch it.
use crate::invstore::{draw, draw_unmixed};

const HOLDER: &str = "ref:test.esm:000901";
const LIST: &str = "test.esm:000830";
const PICKS: [u64; 5] = [2, 3, 4, 7, 10];
/// Upper 0.001 points of the chi-square distribution, by degrees of freedom.
const CHI_001: [(usize, f64); 9] = [
    (1, 10.828),
    (2, 13.816),
    (3, 16.266),
    (6, 22.458),
    (8, 26.124),
    (9, 27.877),
    (15, 37.697),
    (48, 84.037),
    (99, 148.230),
];
/// The two-sided 0.001 point of the standard normal distribution.
const Z_001: f64 = 3.291;

type Source = fn(u64, &str, &str, u64, &str) -> u64;

fn critical(df: usize) -> f64 {
    CHI_001.iter().find(|(d, _)| *d == df).unwrap().1
}

fn chi(observed: &[u64], expected: &[f64]) -> f64 {
    observed
        .iter()
        .zip(expected)
        .map(|(o, e)| (*o as f64 - e).powi(2) / e)
        .sum()
}

/// Sequences of picks `% n`, each one run of consecutive numbers.
fn sequences(source: Source, n: u64, by_seed: bool) -> Vec<Vec<u64>> {
    if by_seed {
        // Consecutive seeds, draw number 1.
        vec![(0..32_768u64)
            .map(|s| source(s, HOLDER, LIST, 1, "pick") % n)
            .collect()]
    } else {
        // Consecutive draw numbers, 32 seeds.
        (0..32u64)
            .map(|s| {
                (1..=1024u64)
                    .map(|k| source(s, HOLDER, LIST, k, "pick") % n)
                    .collect()
            })
            .collect()
    }
}

/// The battery's failures for one source, each with its statistic; every
/// statistic is printed.
fn battery(name: &str, source: Source) -> Vec<String> {
    let mut failed = Vec::new();
    let mut check = |what: String, stat: f64, limit: f64| {
        let ok = stat < limit;
        println!(
            "{name}: {what}: {stat:.2} against {limit:.3}: {}",
            if ok { "pass" } else { "FAIL" }
        );
        if !ok {
            failed.push(format!("{what}: {stat:.2}"));
        }
    };
    for by_seed in [false, true] {
        let over = if by_seed {
            "consecutive seeds"
        } else {
            "consecutive draw numbers"
        };
        for n in PICKS {
            let k = n as usize;
            let seqs = sequences(source, n, by_seed);
            let mut counts = vec![0u64; k];
            let mut pairs = vec![0u64; k * k];
            for seq in &seqs {
                for p in seq {
                    counts[*p as usize] += 1;
                }
                for w in seq.as_chunks::<2>().0 {
                    pairs[w[0] as usize * k + w[1] as usize] += 1;
                }
            }
            let total: u64 = counts.iter().sum();
            let uniform = chi(&counts, &vec![total as f64 / n as f64; k]);
            check(format!("{over}, % {n}, uniform"), uniform, critical(k - 1));
            let p: u64 = pairs.iter().sum();
            let serial = chi(&pairs, &vec![p as f64 / (k * k) as f64; k * k]);
            check(format!("{over}, % {n}, pairs"), serial, critical(k * k - 1));
            if n == 2 {
                let (mut runs, mut mean, mut var) = (0.0, 0.0, 0.0);
                for seq in &seqs {
                    let ones = seq.iter().filter(|p| **p == 1).count() as f64;
                    let len = seq.len() as f64;
                    let zeros = len - ones;
                    runs += 1.0 + seq.windows(2).filter(|w| w[0] != w[1]).count() as f64;
                    mean += 2.0 * ones * zeros / len + 1.0;
                    var +=
                        2.0 * ones * zeros * (2.0 * ones * zeros - len) / (len * len * (len - 1.0));
                }
                let z = (runs - mean) / var.sqrt();
                println!("{name}: {over}, % 2, runs {runs} against {mean:.1} expected");
                check(format!("{over}, % 2, runs |z|"), z.abs(), Z_001);
            }
        }
    }
    failed
}

#[test]
fn the_declared_source_is_uniform_and_each_pick_independent_of_the_last() {
    let failed = battery("mixed", draw);
    assert!(failed.is_empty(), "{failed:?}");
}

#[test]
fn the_source_before_the_mix_fails_the_same_tests() {
    let failed = battery("unmixed", draw_unmixed);
    let mut must: Vec<String> = PICKS
        .iter()
        .map(|n| format!("consecutive draw numbers, % {n}, pairs"))
        .collect();
    must.push("consecutive draw numbers, % 2, runs |z|".into());
    must.push("consecutive seeds, % 2, runs |z|".into());
    for m in &must {
        assert!(
            failed.iter().any(|f| f.starts_with(m.as_str())),
            "{m}: {failed:?}"
        );
    }
    // Strictly alternating: the pick between two entries is the parity of
    // the draw number, flipped or not by the other bytes.
    for seed in 0..8 {
        let first = draw_unmixed(seed, HOLDER, LIST, 1, "pick") % 2;
        for k in 1..=64u64 {
            assert_eq!(
                draw_unmixed(seed, HOLDER, LIST, k, "pick") % 2,
                first ^ ((k - 1) % 2)
            );
        }
    }
}

#[test]
fn the_declared_source_is_reproducible_and_the_mix_is_its_only_change() {
    for (s, k) in [(0, 1), (1, 1), (1, 2), (u64::MAX, 7)] {
        let d = draw(s, HOLDER, LIST, k, "pick");
        assert_eq!(d, draw(s, HOLDER, LIST, k, "pick"));
        assert_eq!(
            d,
            crate::invstore::mix(draw_unmixed(s, HOLDER, LIST, k, "pick"))
        );
    }
    // Pinned: a change to the source changes every seeded output.
    assert_eq!(draw(1, HOLDER, LIST, 1, "pick"), PINNED);
}

const PINNED: u64 = 11_207_710_904_696_028_097;
