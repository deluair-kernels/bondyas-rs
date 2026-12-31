#![forbid(unsafe_code)]
use bondyas_core::*;
use std::error::Error as StdError;
use std::io::{self, Write};

fn run() -> std::result::Result<(), Box<dyn StdError>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [mode, issue, maturity, settle, coupon, frequency, value] = args.as_slice() else {
        return Err("usage: bondyas price|yield ISSUE MATURITY SETTLEMENT COUPON FREQUENCY VALUE (ISO dates, decimal rates)".into());
    };
    let cal = Calendar::default();
    let bond = Bond {
        calendar: &cal,
        schedule: Schedule {
            issue: issue.parse()?,
            maturity: maturity.parse()?,
            frequency: frequency.parse()?,
            stub: Stub::ShortFirst,
            eom: false,
            basis: Basis::Icma,
            roll: Roll::None,
            ex_days: 0,
        },
        coupon: Coupon::Fixed(coupon.parse()?),
        sinking: None,
        inflation: None,
    };
    let cf = bond.cashflows(settle.parse()?)?;
    let y = match mode.as_str() {
        "price" => value.parse()?,
        "yield" => cf.ytm(value.parse()?)?,
        _ => return Err("expected price or yield".into()),
    };
    let r = cf.risk(y)?;
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "yield,clean,dirty,accrued,macaulay,modified,convexity,dv01"
    )?;
    writeln!(
        out,
        "{y},{},{},{},{},{},{},{}",
        r.clean, r.dirty, cf.accrued, r.macaulay, r.modified, r.convexity, r.dv01
    )?;
    writeln!(out, "payment,interest,principal,street_years")?;
    for p in cf.flows {
        writeln!(
            out,
            "{},{},{},{}",
            p.date, p.interest, p.principal, p.street
        )?
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
