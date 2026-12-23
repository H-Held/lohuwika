// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#105: a run of a second as it is against its last period repeated.

mod speed_medium {
    use lohuwika_core::emi::{measure, Setup};

    /// Pulses of 1 V and 100 ns every millisecond.
    fn pulses(count: u32) -> Vec<(f64, f64)> {
        let mut p = vec![(0.0, 0.0)];
        for k in 0..count {
            let t = f64::from(k) * 1e-3 + 0.5e-3;
            p.extend([(t, 0.0), (t, 1.0), (t + 1e-7, 1.0), (t + 1e-7, 0.0)]);
        }
        p.push((f64::from(count) * 1e-3, 0.0));
        p
    }

    #[test]
    fn long_run_reads_as_the_repeated_period() {
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let setup = |period| Setup {
            period,
            quasi_peak: true,
            threads,
        };
        let long = measure(&pulses(1000), &setup(None)).expect("levels");
        let short = measure(&pulses(2), &setup(Some(1e-3))).expect("levels");
        assert_eq!(long.len(), 14_926);
        assert_eq!(long.len(), short.len());
        for (a, b) in long.iter().zip(&short) {
            assert!((a.freq_hz - b.freq_hz).abs() < 1e-3);
            assert!((a.peak - b.peak).abs() < 0.2, "{a:?} {b:?}");
            assert!((a.average - b.average).abs() < 0.2, "{a:?} {b:?}");
            let (x, y) = (a.quasi_peak.expect("1 s"), b.quasi_peak.expect("period"));
            assert!((x - y).abs() < 0.3, "{a:?} {b:?}");
        }
    }
}
