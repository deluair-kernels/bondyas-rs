use crate::*;
use std::collections::BTreeMap;

pub type Series = BTreeMap<Date, f64>;
#[derive(Clone, Copy)]
pub enum Overnight {
    Sofr,
    Estr,
    Sonia,
}
#[derive(Clone, Copy)]
pub struct Rfr<'a> {
    pub index: Overnight,
    pub rates: &'a Series,
    pub lookback: u16,
    pub observation_shift: bool,
    pub lockout: u16,
    pub margin: f64,
}
impl Rfr<'_> {
    pub fn interest(self, a: Date, b: Date, cal: &Calendar) -> Result<f64> {
        if b <= a {
            return Err(Error::Schedule);
        }
        let denom = if matches!(self.index, Overnight::Sonia) {
            365.
        } else {
            360.
        };
        let mut x = cal.roll(a, Roll::Preceding)?;
        let freeze = cal.shift(b, -1 - i32::from(self.lockout))?;
        if freeze < x {
            return Err(Error::Terms);
        }
        let mut obs = cal.shift(x, -i32::from(self.lookback))?;
        let mut fixing = obs;
        let mut log = Sum::default();
        while x < b {
            let y = cal.shift(x, 1)?;
            if x <= freeze {
                fixing = obs;
            }
            let next = if self.lookback == 0 {
                y
            } else {
                cal.shift(obs, 1)?
            };
            let weight = if self.observation_shift {
                if x < a || y > b {
                    return Err(Error::Schedule);
                }
                obs.until(next)
            } else {
                x.max(a).until(y.min(b))
            };
            let r = self.rates.get(&fixing).ok_or(Error::MissingRate(fixing))?;
            log.add(finite((r * weight as f64 / denom).ln_1p())?);
            x = y;
            obs = next;
        }
        finite(log.get().exp_m1() + self.margin * a.until(b) as f64 / denom)
    }
}
#[derive(Clone, Copy)]
pub enum Coupon<'a> {
    Fixed(f64),
    Steps(&'a Series),
    Floating(Rfr<'a>),
}
#[derive(Clone, Copy)]
pub enum Linker {
    Tips,
    Oatei,
    UkTi,
}
#[derive(Clone, Copy)]
pub struct Inflation<'a> {
    pub market: Linker,
    pub monthly: &'a Series,
    pub base: f64,
}
impl Inflation<'_> {
    pub fn ratio(self, d: Date) -> Result<f64> {
        let (y, m, day) = d.ymd();
        let first = Date::new(y, m, 1)?;
        let get = |k| -> Result<f64> {
            let key = first.months(k, false)?;
            let x = *self.monthly.get(&key).ok_or(Error::MissingIndex(key))?;
            if finite(x)? <= 0. {
                return Err(Error::Terms);
            }
            Ok(x)
        };
        if finite(self.base)? <= 0. {
            return Err(Error::Terms);
        }
        let mut v = get(-3)?;
        if day > 1 {
            v += (get(-2)? - v) * f64::from(day - 1)
                / f64::from(first.until(first.months(1, false)?))
        }
        let round = |x: f64| (x * 100000.).round() / 100000.;
        if matches!(self.market, Linker::Tips) {
            v = round(v)
        }
        let ratio = finite(v / self.base)?;
        finite(if matches!(self.market, Linker::Oatei) {
            ratio
        } else {
            round(ratio)
        })
    }
}
#[derive(Clone, Copy)]
pub struct Bond<'a> {
    pub schedule: Schedule,
    pub calendar: &'a Calendar,
    pub coupon: Coupon<'a>,
    /// Principal repaid per original 100 at unadjusted period ends.
    pub sinking: Option<&'a Series>,
    pub inflation: Option<Inflation<'a>>,
}
#[derive(Clone, Copy, Debug)]
pub struct Flow {
    pub date: Date,
    pub years: f64,
    pub street: f64,
    pub interest: f64,
    pub principal: f64,
    pub outstanding: f64,
}
impl Flow {
    pub fn amount(self) -> f64 {
        self.interest + self.principal
    }
}
#[derive(Clone, Debug)]
pub struct Cashflows {
    pub accrued: f64,
    pub flows: Vec<Flow>,
    pub frequency: u8,
}
impl Bond<'_> {
    pub fn cashflows(self, settle: Date) -> Result<Cashflows> {
        let s = self.schedule;
        if matches!(self.coupon, Coupon::Floating(_)) && self.inflation.is_some() {
            return Err(Error::Terms);
        }
        if settle < s.issue {
            return Err(Error::Schedule);
        }
        let periods = s.periods(self.calendar)?;
        let valid = |d: Date| periods.binary_search_by_key(&d, |p| p.end).is_ok();
        if let Some(map) = self.sinking
            && map.keys().any(|d| *d == s.maturity || !valid(*d))
        {
            return Err(Error::Terms);
        }
        if let Coupon::Steps(map) = self.coupon
            && (!map.contains_key(&s.issue)
                || map.iter().any(|(d, r)| {
                    !r.is_finite() || *d == s.maturity || (*d != s.issue && !valid(*d))
                }))
        {
            return Err(Error::Terms);
        }
        let mut outstanding = 100.;
        let mut flows = Vec::with_capacity(periods.len());
        let mut accrued = Sum::default();
        let mut time = Sum::default();
        for p in periods {
            let last = p.end == s.maturity;
            let repay = if last {
                outstanding
            } else {
                self.sinking
                    .and_then(|v| v.get(&p.end))
                    .copied()
                    .unwrap_or(0.)
            };
            if !last && (finite(repay)? < 0. || repay >= outstanding) {
                return Err(Error::Terms);
            }
            let face = outstanding;
            outstanding -= repay;
            if settle < p.end {
                time.add(p.fraction(settle.max(p.start), p.end, Basis::Icma)?)
            }
            if p.payment <= settle {
                continue;
            }
            let fraction = |b| p.fraction(p.start, b, s.basis);
            let earned = |b| -> Result<f64> {
                if b <= p.start {
                    return Ok(0.);
                }
                let rate = match self.coupon {
                    Coupon::Fixed(r) => r,
                    Coupon::Steps(v) => *v.range(..=p.start).next_back().ok_or(Error::Terms)?.1,
                    Coupon::Floating(r) => return r.interest(p.start, b, self.calendar),
                };
                finite(rate * fraction(b)?)
            };
            let ratio = |d| self.inflation.map_or(Ok(1.), |v| v.ratio(d));
            let idx = ratio(p.end)?;
            let redemption = if last
                && self
                    .inflation
                    .is_some_and(|v| !matches!(v.market, Linker::UkTi))
            {
                idx.max(1.)
            } else {
                idx
            };
            let full = finite(face * earned(p.end)? * idx)?;
            let detached = settle >= p.ex;
            if settle > p.start || detached {
                let part = if settle <= p.start {
                    0.
                } else if settle >= p.end {
                    full
                } else {
                    match self.coupon {
                        Coupon::Floating(r) => {
                            // Preserve the contractual lockout window when accruing a partial coupon.
                            let mut partial = r;
                            let mut end = p.end;
                            for _ in 0..r.lockout {
                                end = self.calendar.shift(end, -1)?;
                                if end >= settle {
                                    partial.lockout -= 1
                                }
                            }
                            face * partial.interest(p.start, settle, self.calendar)?
                        }
                        _ => face * earned(settle)? * ratio(settle)?,
                    }
                };
                accrued.add(part - if detached { full } else { 0. });
            }
            let street = if settle >= p.end {
                settle.until(p.payment) as f64 / 365.
            } else {
                time.0 + time.1
            };
            flows.push(Flow {
                date: p.payment,
                years: settle.until(p.payment) as f64 / 365.,
                street,
                interest: if detached { 0. } else { full },
                principal: finite(repay * redemption)?,
                outstanding: face,
            });
        }
        if flows.is_empty() {
            return Err(Error::Schedule);
        }
        Ok(Cashflows {
            flows,
            frequency: s.frequency,
            accrued: finite(accrued.get())?,
        })
    }
}
