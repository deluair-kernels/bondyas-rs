use crate::*;
#[derive(Debug)]
pub struct Risk {
    pub dirty: f64,
    pub clean: f64,
    pub macaulay: f64,
    pub modified: f64,
    pub convexity: f64,
    pub dv01: f64,
}
#[derive(Debug)]
pub struct Spreads {
    pub g: f64,
    pub i: f64,
    pub z: f64,
    pub asw_par: f64,
    pub asw_proceeds: f64,
}
#[derive(Debug)]
pub struct Horizon {
    pub carry: f64,
    pub roll: f64,
    pub horizon_dirty: f64,
}
#[derive(Clone, Copy)]
pub enum Exercise {
    Call,
    Put,
}
#[derive(Clone, Copy)]
pub struct OptionDate {
    pub date: Date,
    pub price: f64,
    pub kind: Exercise,
}
pub struct Curve(Vec<(f64, f64)>);
impl Curve {
    pub fn new(points: &[(f64, f64)]) -> Result<Self> {
        if points.is_empty()
            || points
                .iter()
                .any(|&(t, r)| !t.is_finite() || t < 0. || !r.is_finite())
            || points.windows(2).any(|v| v[0].0 >= v[1].0)
        {
            return Err(Error::Curve);
        }
        Ok(Self(points.to_vec()))
    }
    pub fn rate(&self, t: f64) -> Result<f64> {
        if finite(t)? < 0. {
            return Err(Error::Domain);
        }
        let i = self.0.partition_point(|p| p.0 < t);
        if i == 0 {
            return Ok(self.0[0].1);
        }
        let (a, x) = self.0[i - 1];
        if i == self.0.len() {
            return Ok(x);
        }
        let (b, y) = self.0[i];
        finite(x + (y - x) * ((t - a) / (b - a)))
    }
    pub fn discount(&self, t: f64) -> Result<f64> {
        finite((-self.rate(t)? * t).exp())
    }
}
/// Continuous discount exponent. Safeguard Newton with a monotone bracket.
fn solve(legs: impl Iterator<Item = (f64, f64)> + Clone, target: f64) -> Result<f64> {
    if finite(target)? <= 0. {
        return Err(Error::Domain);
    }
    let mut first = f64::INFINITY;
    for (t, c) in legs.clone() {
        if t <= 0. || !t.is_finite() || !c.is_finite() || c < 0. {
            return Err(Error::AmbiguousYield);
        }
        if c > 0. {
            first = first.min(t);
        }
    }
    if !first.is_finite() {
        return Err(Error::NoRoot);
    }
    // Even the earliest positive leg decays by more than the f64 dynamic range.
    let bound = 1600. / first;
    let (mut lo, mut hi, mut x) = (-bound, bound, 0.04_f64.min(bound / 2.));
    for _ in 0..128 {
        let mut pv = Sum::default();
        let mut duration = Sum::default();
        for (t, c) in legs.clone() {
            if c == 0. {
                continue;
            }
            let p = c * (-t * x).exp();
            pv.add(p);
            duration.add(t * p);
        }
        let value = pv.get();
        let diff = value - target;
        if diff.abs() <= target * 2e-14 {
            return Ok(x);
        }
        if diff > 0. || !diff.is_finite() {
            lo = x
        } else {
            hi = x
        }
        // Log-price Newton avoids extreme overshoots on long maturities.
        let next = x + (diff / target).ln_1p() * (value / duration.get());
        x = if next > lo && next < hi && next != x {
            next
        } else {
            (lo + hi) / 2.
        };
    }
    Err(Error::NoRoot)
}
impl Cashflows {
    fn frequency(&self) -> Result<f64> {
        if self.frequency == 0 || self.flows.is_empty() {
            return Err(Error::Terms);
        }
        Ok(self.frequency as f64)
    }
    pub fn dirty(&self, y: f64) -> Result<f64> {
        let f = self.frequency()?;
        let r = finite(f * (y / f).ln_1p())?;
        let mut pv = Sum::default();
        for p in &self.flows {
            pv.add(p.amount() * (-r * p.street).exp())
        }
        finite(pv.get())
    }
    pub fn risk(&self, y: f64) -> Result<Risk> {
        let f = self.frequency()?;
        let q = 1. + y / f;
        let r = finite(f * (y / f).ln_1p())?;
        let (mut pv, mut d, mut c) = (Sum::default(), Sum::default(), Sum::default());
        for flow in &self.flows {
            let t = flow.street;
            let v = flow.amount() * (-r * t).exp();
            pv.add(v);
            d.add(v * t);
            c.add(v * t * (t + 1. / f));
        }
        let dirty = finite(pv.get())?;
        if dirty <= 0. {
            return Err(Error::Domain);
        }
        let macaulay = finite(d.get() / dirty)?;
        let modified = finite(macaulay / q)?;
        Ok(Risk {
            dirty,
            clean: finite(dirty - self.accrued)?,
            macaulay,
            modified,
            convexity: finite(c.get() / dirty / q / q)?,
            dv01: finite(modified * dirty * 1e-4)?,
        })
    }
    fn final_payment(&self) -> Result<(f64, f64)> {
        let [p] = self.flows.as_slice() else {
            return Err(Error::Terms);
        };
        if finite(p.street)? <= 0. || finite(p.amount())? <= 0. {
            return Err(Error::Domain);
        }
        Ok((p.street, p.amount()))
    }
    /// Simple-interest quotation for a single remaining payment on ICMA time.
    pub fn simple_risk(&self, y: f64) -> Result<Risk> {
        let (t, amount) = self.final_payment()?;
        let q = finite(1. + t * y)?;
        if q <= 0. {
            return Err(Error::Domain);
        }
        let dirty = finite(amount / q)?;
        let modified = finite(t / q)?;
        Ok(Risk {
            dirty,
            clean: finite(dirty - self.accrued)?,
            macaulay: t,
            modified,
            convexity: finite(2. * modified * modified)?,
            dv01: finite(1e-4 * dirty * modified)?,
        })
    }
    pub fn simple_yield(&self, clean: f64) -> Result<f64> {
        let (t, amount) = self.final_payment()?;
        let dirty = finite(clean + self.accrued)?;
        if dirty <= 0. {
            return Err(Error::Domain);
        }
        finite((amount - dirty) / dirty / t)
    }
    pub fn ytm(&self, clean: f64) -> Result<f64> {
        let f = self.frequency()?;
        let legs = self.flows.iter().map(|p| (p.street, p.amount()));
        Self::invert(f, legs, clean + self.accrued)
    }
    fn invert(f: f64, legs: impl Iterator<Item = (f64, f64)> + Clone, target: f64) -> Result<f64> {
        let y = finite(f * (solve(legs, target)? / f).exp_m1())?;
        if y <= -f {
            return Err(Error::NoRoot);
        }
        Ok(y)
    }
    /// Minimum scenario yield. Holder puts are opt-in.
    pub fn worst(
        &self,
        clean: f64,
        options: &[OptionDate],
        include_puts: bool,
    ) -> Result<(Date, f64)> {
        if self.flows.windows(2).any(|w| w[0].date >= w[1].date) {
            return Err(Error::Schedule);
        }
        let mut worst = (
            self.flows.last().ok_or(Error::Terms)?.date,
            self.ytm(clean)?,
        );
        for option in options {
            if !include_puts && matches!(option.kind, Exercise::Put) {
                continue;
            }
            if finite(option.price)? <= 0. {
                return Err(Error::Terms);
            }
            let i = self
                .flows
                .binary_search_by_key(&option.date, |p| p.date)
                .map_err(|_| Error::Schedule)?;
            let flow = self.flows[i];
            let redemption = flow.interest + flow.outstanding * option.price / 100.;
            let legs = self.flows[..i]
                .iter()
                .map(|p| (p.street, p.amount()))
                .chain(std::iter::once((flow.street, redemption)));
            let y = Self::invert(self.frequency()?, legs, clean + self.accrued)?;
            if y < worst.1 {
                worst = (option.date, y)
            }
        }
        Ok(worst)
    }
    pub fn pv(&self, curve: &Curve, z: f64) -> Result<f64> {
        finite(z)?;
        let mut sum = Sum::default();
        for p in &self.flows {
            sum.add(p.amount() * (-(curve.rate(p.years)? + z) * p.years).exp())
        }
        finite(sum.get())
    }
    pub fn z_spread(&self, clean: f64, curve: &Curve) -> Result<f64> {
        let legs = self
            .flows
            .iter()
            .map(|p| Ok((p.years, p.amount() * curve.discount(p.years)?)))
            .collect::<Result<Vec<_>>>()?;
        solve(legs.into_iter(), clean + self.accrued)
    }
    /// Both benchmark curves contain nominal yields on the bond quote basis.
    /// Annuity is the discounted floating-leg accrual per unit of notional.
    pub fn spreads(
        &self,
        clean: f64,
        government: &Curve,
        swap: &Curve,
        discount: &Curve,
        annuity: f64,
    ) -> Result<Spreads> {
        let t = self.flows.last().ok_or(Error::Terms)?.years;
        let dirty = clean + self.accrued;
        if finite(annuity)? <= 0. {
            return Err(Error::Domain);
        }
        let y = self.ytm(clean)?;
        let asw_par = finite((self.pv(discount, 0.)? - dirty) / (100. * annuity))?;
        Ok(Spreads {
            g: finite(y - government.rate(t)?)?,
            i: finite(y - swap.rate(t)?)?,
            z: self.z_spread(clean, discount)?,
            asw_par,
            asw_proceeds: finite(asw_par * 100. / dirty)?,
        })
    }
    /// Simple forward rates, plus additive margin, compounded each reset.
    pub fn discount_margin(&self, clean: f64, forwards: &[(f64, f64)]) -> Result<f64> {
        if self.flows.len() != forwards.len() || forwards.is_empty() {
            return Err(Error::Terms);
        }
        let target = finite(clean + self.accrued)?;
        if target <= 0.
            || self
                .flows
                .iter()
                .any(|p| !p.amount().is_finite() || p.amount() < 0.)
        {
            return Err(Error::Domain);
        }
        let mut lo = f64::NEG_INFINITY;
        for &(r, a) in forwards {
            if finite(a)? <= 0. {
                return Err(Error::Domain);
            }
            lo = lo.max(-finite(r)? - 1. / a);
        }
        let value = |margin: f64| {
            let mut log = Sum::default();
            let mut pv = Sum::default();
            for (p, &(r, a)) in self.flows.iter().zip(forwards) {
                log.add(((r + margin) * a).ln_1p());
                if p.amount() > 0. {
                    pv.add(p.amount() * (-(log.0 + log.1)).exp());
                }
            }
            pv.get()
        };
        let mut hi = lo.max(0.) + 1.;
        while value(hi) > target {
            hi = finite(hi * 2.)?;
        }
        for _ in 0..160 {
            let mid = lo / 2. + hi / 2.;
            let v = value(mid);
            if (v - target).abs() <= target * 2e-14 {
                return Ok(mid);
            }
            if mid == lo || mid == hi {
                break;
            }
            if v > target || !v.is_finite() {
                lo = mid
            } else {
                hi = mid
            }
        }
        Err(Error::NoRoot)
    }
    /// Analytic derivatives for linear hat shocks, flat beyond the outer keys.
    pub fn krd(&self, curve: &Curve, z: f64, keys: [f64; 11]) -> Result<[f64; 11]> {
        if keys.iter().any(|t| !t.is_finite() || *t < 0.) || keys.windows(2).any(|w| w[0] >= w[1]) {
            return Err(Error::Curve);
        }
        finite(z)?;
        let mut pv = Sum::default();
        let mut sums: [Sum; 11] = std::array::from_fn(|_| Sum::default());
        for p in &self.flows {
            let t = p.years;
            let discounted = p.amount() * (-(curve.rate(t)? + z) * t).exp();
            pv.add(discounted);
            let v = t * discounted;
            let i = keys.partition_point(|k| *k < t);
            if i == 0 || i == 11 {
                sums[i.min(10)].add(v)
            } else {
                let w = (t - keys[i - 1]) / (keys[i] - keys[i - 1]);
                sums[i - 1].add(v * (1. - w));
                sums[i].add(v * w)
            }
        }
        let price = finite(pv.get())?;
        if price <= 0. {
            return Err(Error::Domain);
        }
        let out = sums.map(|sum| sum.get() / price);
        if out.iter().any(|x| !x.is_finite()) {
            return Err(Error::Domain);
        }
        Ok(out)
    }
    /// Cash retained without reinvestment. Funding is simple ACT/365F.
    pub fn horizon(&self, curve: &Curve, z: f64, h: f64, funding: f64) -> Result<Horizon> {
        if finite(h)? < 0. || h > self.flows.last().ok_or(Error::Terms)?.years {
            return Err(Error::Domain);
        }
        let mut cash = Sum::default();
        let mut frozen = Sum::default();
        let mut rolled = Sum::default();
        for p in &self.flows {
            let t = p.years - h;
            if t <= 0. {
                cash.add(p.amount())
            } else {
                frozen.add(p.amount() * (-(curve.rate(p.years)? + z) * t).exp());
                rolled.add(p.amount() * (-(curve.rate(t)? + z) * t).exp());
            }
        }
        let base = frozen.get();
        let horizon_dirty = finite(rolled.get())?;
        Ok(Horizon {
            carry: finite(cash.get() + base - self.pv(curve, z)? * (1. + funding * h))?,
            roll: finite(horizon_dirty - base)?,
            horizon_dirty,
        })
    }
}
