#![forbid(unsafe_code)]
use bondyas_core::*;
use std::{hint::black_box, time::Instant};
fn main() -> Result<()> {
    let cal = Calendar::default();
    let issue = Date::new(2020, 1, 1)?;
    let bond = Bond {
        calendar: &cal,
        schedule: Schedule {
            issue,
            maturity: issue.months(120, false)?,
            frequency: 2,
            stub: Stub::ShortFirst,
            eom: false,
            basis: Basis::Icma,
            roll: Roll::None,
            ex_days: 0,
        },
        coupon: Coupon::Fixed(0.05),
        sinking: None,
        inflation: None,
    };
    let cf = bond.cashflows(issue)?;
    let rates: Vec<_> = (0..50000).map(|i| i as f64 * 0.000002 - 0.01).collect();
    for _ in 0..8 {
        let start = Instant::now();
        let mut total = 0.;
        for &y in black_box(&rates) {
            total += cf.dirty(y)?
        }
        println!("{} {}", start.elapsed().as_nanos(), black_box(total));
    }
    let prices = rates
        .iter()
        .map(|&y| cf.dirty(y))
        .collect::<Result<Vec<_>>>()?;
    for _ in 0..8 {
        let start = Instant::now();
        let mut total = 0.;
        for &price in black_box(&prices) {
            total += cf.ytm(price)?
        }
        println!("{} {}", start.elapsed().as_nanos(), black_box(total));
    }
    Ok(())
}
