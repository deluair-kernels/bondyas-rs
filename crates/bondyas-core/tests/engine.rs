#![forbid(unsafe_code)]
use bondyas_core::*;
fn d(s: &str) -> Date {
    s.parse().unwrap()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 2e-10, "{a} vs {b}")
}
fn bullet(c: &Calendar) -> Bond<'_> {
    Bond {
        schedule: Schedule {
            issue: d("2023-01-31"),
            maturity: d("2025-01-31"),
            frequency: 2,
            stub: Stub::ShortFirst,
            eom: true,
            basis: Basis::Icma,
            roll: Roll::None,
            ex_days: 0,
        },
        calendar: c,
        coupon: Coupon::Fixed(0.06),
        sinking: None,
        inflation: None,
    }
}
#[test]
fn calendar_boundaries() -> Result<()> {
    let mut c = Calendar::default();
    assert!(Date::new(1900, 2, 29).is_err());
    assert!(Date::new(2000, 2, 29).is_ok());
    assert!("2024-2-29".parse::<Date>().is_err());
    assert!(d("9999-12-31").step(true).is_err());
    assert!(d("0001-01-01").step(false).is_err());
    c.holidays.insert(d("2024-04-01"));
    let sun = d("2024-03-31");
    assert_eq!(c.roll(sun, Roll::Following)?, d("2024-04-02"));
    assert_eq!(c.roll(sun, Roll::ModifiedFollowing)?, d("2024-03-29"));
    assert_eq!(
        c.roll(d("2024-06-01"), Roll::ModifiedPreceding)?,
        d("2024-06-03")
    );
    Ok(())
}
#[test]
fn day_counts() -> Result<()> {
    let c = Calendar::default();
    let mut s = bullet(&c).schedule;
    s.issue = d("2023-08-31");
    s.maturity = d("2024-02-29");
    let p = &s.periods(&c)?[0];
    for (basis, year) in [
        (Basis::Icma, 0.5),
        (Basis::Act360, 182. / 360.),
        (Basis::Act365F, 182. / 365.),
        (Basis::Isda, 123. / 365. + 59. / 366.),
        (Basis::Us30, 179. / 360.),
        (Basis::E30, 179. / 360.),
        (Basis::Isda30, 179. / 360.),
    ] {
        near(p.fraction(p.start, p.end, basis)?, year)
    }
    s.maturity = d("2024-08-31");
    let pp = s.periods(&c)?;
    near(pp[0].fraction(s.issue, p.end, Basis::Isda30)?, 0.5);
    near(pp[1].fraction(p.end, s.maturity, Basis::Us30)?, 0.5);
    near(pp[1].fraction(p.end, s.maturity, Basis::E30)?, 181. / 360.);
    Ok(())
}
#[test]
fn stubs_keep_quasi_dates() -> Result<()> {
    let c = Calendar::default();
    let mut s = bullet(&c).schedule;
    s.issue = d("2023-04-30");
    let short = s.periods(&c)?;
    near(
        short[0].fraction(s.issue, short[0].end, Basis::Icma)?,
        92. / 362.,
    );
    s.stub = Stub::LongFirst;
    let long = s.periods(&c)?;
    near(
        long[0].fraction(s.issue, long[0].end, Basis::Icma)?,
        0.5 + 92. / 362.,
    );
    s.stub = Stub::LongLast;
    let end = s.periods(&c)?;
    assert_eq!(end[2].start, d("2024-04-30"));
    near(
        end[2].fraction(end[2].start, s.maturity, Basis::Icma)?,
        0.5 + 92. / 362.,
    );
    s.stub = Stub::ShortLast;
    assert_eq!(s.periods(&c)?.len(), 4);
    Ok(())
}
#[test]
fn accrual_ex_and_sinking() -> Result<()> {
    let c = Calendar::default();
    let mut b = bullet(&c);
    let sink = Series::from([(d("2023-07-31"), 40.)]);
    let steps = Series::from([(b.schedule.issue, 0.06), (d("2023-07-31"), 0.08)]);
    b.sinking = Some(&sink);
    b.coupon = Coupon::Steps(&steps);
    b.schedule.ex_days = 2;
    let cf = b.cashflows(d("2023-07-27"))?;
    near(cf.accrued, -3. * 4. / 181.);
    near(cf.flows[0].interest, 0.);
    near(cf.flows[0].principal, 40.);
    near(cf.flows[1].interest, 2.4);
    near(cf.flows[3].principal, 60.);
    let paid = b.cashflows(d("2023-07-31"))?;
    near(paid.accrued, 0.);
    assert_eq!(paid.flows.len(), 3);
    Ok(())
}
#[test]
fn rfr_weights_and_lockout() -> Result<()> {
    let c = Calendar::default();
    let rates = Series::from([(d("2024-01-04"), 0.03), (d("2024-01-05"), 0.04)]);
    let mut r = Rfr {
        index: Overnight::Sofr,
        rates: &rates,
        lookback: 1,
        observation_shift: false,
        lockout: 0,
        margin: 0.001,
    };
    let a = d("2024-01-05");
    let b = d("2024-01-09");
    near(
        r.interest(a, b, &c)?,
        (1. + 0.09 / 360.) * (1. + 0.04 / 360.) - 1. + 0.004 / 360.,
    );
    r.observation_shift = true;
    near(
        r.interest(a, b, &c)?,
        (1. + 0.03 / 360.) * (1. + 0.12 / 360.) - 1. + 0.004 / 360.,
    );
    r.index = Overnight::Sonia;
    r.lockout = 1;
    near(
        r.interest(a, b, &c)?,
        (1. + 0.03 / 365.) * (1. + 0.09 / 365.) - 1. + 0.004 / 365.,
    );
    r.index = Overnight::Estr;
    r.lockout = 0;
    assert!(matches!(
        r.interest(a, d("2024-01-10"), &c),
        Err(Error::MissingRate(_))
    ));
    let mut bond = bullet(&c);
    bond.schedule.issue = a;
    bond.schedule.maturity = b;
    bond.schedule.eom = false;
    bond.coupon = Coupon::Floating(r);
    let cf = bond.cashflows(d("2024-01-08"))?;
    near(cf.accrued, 100. * 0.033 / 360.);
    near(cf.flows[0].interest, 100. * r.interest(a, b, &c)?);
    Ok(())
}
#[test]
fn lag_floor_and_interpolation() -> Result<()> {
    let c = Calendar::default();
    let mut b = bullet(&c);
    b.schedule.issue = d("2024-01-16");
    b.schedule.maturity = d("2024-07-16");
    b.schedule.eom = false;
    let monthly = Series::from([(d("2024-04-01"), 90.), (d("2024-05-01"), 93.1)]);
    for market in [Linker::Tips, Linker::Oatei, Linker::UkTi] {
        b.inflation = Some(Inflation {
            market,
            monthly: &monthly,
            base: 100.,
        });
        let x = b.cashflows(b.schedule.issue)?.flows[0];
        near(x.interest, 3. * 0.915);
        near(
            x.principal,
            if matches!(market, Linker::UkTi) {
                91.5
            } else {
                100.
            },
        );
    }
    Ok(())
}
#[test]
fn par_and_yield_inversion() -> Result<()> {
    let c = Calendar::default();
    let b = bullet(&c);
    let cf = b.cashflows(b.schedule.issue)?;
    near(cf.dirty(0.06)?, 100.);
    let mut seed = 7_u64;
    for _ in 0..512 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let y = seed as f64 / u64::MAX as f64 - 0.25;
        near(cf.ytm(cf.dirty(y)?)?, y)
    }
    Ok(())
}
#[test]
fn zero_closed_form_and_derivatives() -> Result<()> {
    let c = Calendar::default();
    let mut b = bullet(&c);
    b.coupon = Coupon::Fixed(0.);
    let cf = b.cashflows(b.schedule.issue)?;
    let r = cf.risk(0.1)?;
    near(r.dirty, 100. / 1.05_f64.powi(4));
    near(r.macaulay, 2.);
    near(r.modified, 2. / 1.05);
    near(r.convexity, 5. / 1.05_f64.powi(2));
    near(r.dv01, 0.0001 * r.dirty * r.modified);
    Ok(())
}
#[test]
fn options_and_margin() -> Result<()> {
    let c = Calendar::default();
    let b = bullet(&c);
    let cf = b.cashflows(b.schedule.issue)?;
    let opts = [
        OptionDate {
            date: cf.flows[1].date,
            price: 99.,
            kind: Exercise::Call,
        },
        OptionDate {
            date: cf.flows[0].date,
            price: 98.,
            kind: Exercise::Put,
        },
    ];
    assert_eq!(cf.worst(100., &opts, false)?.0, opts[0].date);
    near(cf.worst(100., &opts, true)?.1, 0.02);
    near(cf.discount_margin(100., &[(0.05, 0.5); 4])?, 0.01);
    Ok(())
}
#[test]
fn spreads_and_krd() -> Result<()> {
    let c = Calendar::default();
    let b = bullet(&c);
    let cf = b.cashflows(b.schedule.issue)?;
    let curve = Curve::new(&[(0., 0.02), (3., 0.05)])?;
    let clean = cf.pv(&curve, 0.007)?;
    let s = cf.spreads(
        clean,
        &Curve::new(&[(0., 0.03)])?,
        &Curve::new(&[(0., 0.04)])?,
        &curve,
        1.9,
    )?;
    near(s.z, 0.007);
    near(s.g - s.i, 0.01);
    near(s.asw_par * 190., cf.pv(&curve, 0.)? - clean);
    near(s.asw_proceeds * clean, s.asw_par * 100.);
    let keys = [0.25, 0.5, 1., 2., 3., 5., 7., 10., 15., 20., 30.];
    let krd = cf.krd(&curve, s.z, keys)?;
    let h = 1e-6;
    let fd = (cf.pv(&curve, s.z - h)? - cf.pv(&curve, s.z + h)?) / (2. * h * clean);
    assert!((krd.iter().sum::<f64>() - fd).abs() < 1e-8);
    let horizon = cf.horizon(&curve, s.z, 0.6, 0.04)?;
    near(
        horizon.carry + horizon.roll,
        3. + horizon.horizon_dirty - clean * 1.024,
    );
    near(
        cf.horizon(&Curve::new(&[(0., 0.04)])?, 0., 1., 0.)?.roll,
        0.,
    );
    Ok(())
}
#[test]
fn invalid_inputs() -> Result<()> {
    let c = Calendar::default();
    let mut b = bullet(&c);
    assert!(b.cashflows(b.schedule.maturity).is_err());
    let cf = b.cashflows(b.schedule.issue)?;
    for bad in [f64::NAN, f64::INFINITY, -2.] {
        assert!(cf.risk(bad).is_err());
        assert!(cf.ytm(bad).is_err())
    }
    assert!(Curve::new(&[(1., 0.), (1., 0.)]).is_err());
    assert!(cf.discount_margin(100., &[]).is_err());
    b.schedule.frequency = 0;
    assert!(b.cashflows(b.schedule.issue).is_err());
    b.schedule.frequency = 2;
    b.coupon = Coupon::Fixed(-0.02);
    assert_eq!(
        b.cashflows(b.schedule.issue)?.ytm(100.),
        Err(Error::AmbiguousYield)
    );
    Ok(())
}

#[test]
fn treasury_appendix_b_april_1996() -> Result<()> {
    // 31 CFR Part 356, Appendix B, PDF page 27.
    let monthly = Series::from([(d("1996-01-01"), 154.40), (d("1996-02-01"), 154.90)]);
    let tips = Inflation {
        market: Linker::Tips,
        monthly: &monthly,
        base: 154.63333,
    };
    near(tips.ratio(d("1996-04-15"))?, 1.);
    near(tips.ratio(d("1996-04-16"))?, 1.00011);
    assert!(matches!(
        tips.ratio(d("1996-05-16")),
        Err(Error::MissingIndex(_))
    ));
    Ok(())
}

#[test]
fn key_shocks_match_independent_repricing() -> Result<()> {
    let c = Calendar::default();
    let mut b = bullet(&c);
    b.schedule.maturity = d("2055-01-31");
    let cf = b.cashflows(d("2023-04-15"))?;
    let keys = [0.25, 0.5, 1., 2., 3., 5., 7., 10., 15., 20., 30.];
    let base = Curve::new(&[(0., 0.04)])?;
    let risk = cf.krd(&base, 0.01, keys)?;
    let price = cf.pv(&base, 0.01)?;
    for (i, exposure) in risk.iter().enumerate() {
        let shocked = |bump| {
            let mut nodes = keys.map(|k| (k, 0.04));
            nodes[i].1 += bump;
            cf.pv(&Curve::new(&nodes)?, 0.01)
        };
        let h = 1e-6;
        let numerical = (shocked(-h)? - shocked(h)?) / (2. * h * price);
        assert!((numerical - exposure).abs() < 1e-8);
    }
    near(cf.ytm(cf.risk(-0.2)?.clean)?, -0.2);
    Ok(())
}
