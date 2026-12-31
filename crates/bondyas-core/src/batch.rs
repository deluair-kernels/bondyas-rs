use crate::{Error, Result};

/// Regular semiannual bullets valued on a coupon boundary, per 100.
/// A block shares its remaining coupon count. All rates are annual decimals.
#[derive(Clone, Copy)]
pub struct Bullets {
    periods: u16,
}

// Double a geometric series, then append a term for a set bit. This
// avoids division by yield, including at par with zero or negative yields.
#[inline(always)]
fn factors<const RISK: bool, const N: usize>(
    n: u16,
    rates: [f64; N],
) -> ([f64; N], [f64; N], [f64; N]) {
    let q = rates.map(|r| 1. / (1. + r * 0.5));
    let (mut df, mut ann, mut moment) = (q, q, q);
    let mut k = 1;
    for bit in (0..n.ilog2()).rev() {
        for i in 0..N {
            if RISK {
                moment[i] += df[i] * (moment[i] + f64::from(k) * ann[i]);
            }
            ann[i] *= 1. + df[i];
            df[i] *= df[i];
        }
        k *= 2;
        if n & (1 << bit) != 0 {
            k += 1;
            for i in 0..N {
                df[i] *= q[i];
                ann[i] += df[i];
                if RISK {
                    moment[i] += f64::from(k) * df[i];
                }
            }
        }
    }
    (df, ann, moment)
}

impl Bullets {
    pub fn new(periods: u16) -> Result<Self> {
        if periods == 0 {
            return Err(Error::Terms);
        }
        Ok(Self { periods })
    }

    pub fn prices(self, coupons: &[f64], yields: &[f64], output: &mut [f64]) -> Result<()> {
        if coupons.len() != yields.len() || output.len() != yields.len() {
            return Err(Error::Terms);
        }
        const N: usize = 8;
        let mut valid = [true; N];
        let (blocks, tail) = yields.as_chunks::<N>();
        for ((rates, c), dst) in blocks
            .iter()
            .zip(coupons.as_chunks::<N>().0)
            .zip(output.as_chunks_mut::<N>().0)
        {
            let (df, ann, _) = factors::<false, N>(self.periods, *rates);
            for i in 0..N {
                dst[i] = 100. * df[i] + 50. * c[i] * ann[i];
                valid[i] &= (rates[i] > -2.) & (rates[i] <= f64::MAX) & dst[i].is_finite();
            }
        }
        for (i, &y) in tail.iter().enumerate() {
            let j = blocks.len() * N + i;
            let (df, ann, _) = factors::<false, 1>(self.periods, [y]);
            output[j] = 100. * df[0] + 50. * coupons[j] * ann[0];
            valid[i] &= (y > -2.) & (y <= f64::MAX) & output[j].is_finite();
        }
        if valid.contains(&false) {
            return Err(Error::Domain);
        }
        Ok(())
    }

    pub fn yields(self, coupons: &[f64], prices: &[f64], output: &mut [f64]) -> Result<()> {
        if coupons.len() != prices.len() || output.len() != prices.len() {
            return Err(Error::Terms);
        }
        const N: usize = 8;
        let (groups, tail) = coupons.as_chunks::<N>();
        for ((c, p), dst) in groups
            .iter()
            .zip(prices.as_chunks::<N>().0)
            .zip(output.as_chunks_mut::<N>().0)
        {
            // Three vector Newton updates cover small daily moves. Certify
            // each result by repricing and bracket the remaining outliers.
            let mut y = *c;
            for _ in 0..3 {
                let (df, ann, moment) = factors::<true, N>(self.periods, y);
                for i in 0..N {
                    let diff = 100. * df[i] + 50. * c[i] * ann[i] - p[i];
                    let slope = 100. * f64::from(self.periods) * df[i] + 50. * c[i] * moment[i];
                    y[i] += (2. + y[i]) * diff / slope;
                }
            }
            let (df, ann, _) = factors::<false, N>(self.periods, y);
            for i in 0..N {
                let diff = 100. * df[i] + 50. * c[i] * ann[i] - p[i];
                dst[i] = if c[i] >= 0. && p[i] > 0. && y[i] > -2. && diff.abs() <= 2e-14 * p[i] {
                    y[i]
                } else {
                    self.solve(c[i], p[i])?
                };
            }
        }
        for (i, &c) in tail.iter().enumerate() {
            let j = groups.len() * N + i;
            output[j] = self.solve(c, prices[j])?;
        }
        Ok(())
    }

    fn solve(self, coupon: f64, price: f64) -> Result<f64> {
        if !coupon.is_finite() || coupon < 0. || !price.is_finite() || price <= 0. {
            return Err(Error::Domain);
        }
        let (mut lo, mut hi, mut y) = (-2., f64::INFINITY, coupon);
        let mut steps = 0;
        loop {
            let ([df], [ann], [moment]) = factors::<true, 1>(self.periods, [y]);
            let residual = 100. * df + 50. * coupon * ann - price;
            if residual.abs() <= 2e-14 * price {
                return Ok(y);
            }
            if residual > 0. || !residual.is_finite() {
                lo = y;
            } else {
                hi = y;
            }
            let slope = 100. * f64::from(self.periods) * df + 50. * coupon * moment;
            let next = y + (2. + y) * residual / slope;
            y = if next > lo && next < hi {
                next
            } else if hi.is_finite() {
                lo * 0.5 + hi * 0.5
            } else {
                2. * y + 1.
            };
            steps += 1;
            if steps >= 128 {
                return Err(Error::NoRoot);
            }
        }
    }
}
