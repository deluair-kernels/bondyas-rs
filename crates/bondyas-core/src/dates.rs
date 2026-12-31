use crate::{Error, Result, Sum};
use std::collections::BTreeSet;
#[derive(Clone, Copy, Debug, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct Date(i32, i32, i32);
fn days(y: i32, m: i32) -> i32 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
impl Date {
    pub fn new(y: i32, m: i32, d: i32) -> Result<Self> {
        if (1..=9999).contains(&y) && (1..=12).contains(&m) && (1..=days(y, m)).contains(&d) {
            Ok(Self(y, m, d))
        } else {
            Err(Error::Date)
        }
    }
    pub fn ymd(self) -> (i32, i32, i32) {
        (self.0, self.1, self.2)
    }
    pub fn eom(self) -> bool {
        self.2 == days(self.0, self.1)
    }
    pub fn months(self, n: i32, eom: bool) -> Result<Self> {
        let k = (self.0 * 12 + self.1 - 1)
            .checked_add(n)
            .ok_or(Error::Date)?;
        let (y, m) = (k.div_euclid(12), k.rem_euclid(12) + 1);
        Self::new(
            y,
            m,
            if eom {
                days(y, m)
            } else {
                self.2.min(days(y, m))
            },
        )
    }
    fn serial(self) -> i32 {
        let y = self.0 - 1;
        365 * y + y / 4 - y / 100
            + y / 400
            + (1..self.1).map(|m| days(self.0, m)).sum::<i32>()
            + self.2
            - 1
    }
    pub fn until(self, b: Self) -> i32 {
        b.serial() - self.serial()
    }
    pub fn step(self, forward: bool) -> Result<Self> {
        if forward && self.eom() {
            return Self(self.0, self.1, 1).months(1, false);
        }
        if !forward && self.2 == 1 {
            return self.months(-1, true);
        }
        Self::new(self.0, self.1, self.2 + if forward { 1 } else { -1 })
    }
}
impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.0, self.1, self.2)
    }
}
impl std::str::FromStr for Date {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let mut p = s.split('-');
        let mut next = || p.next().and_then(|v| v.parse().ok()).ok_or(Error::Date);
        let d = Self::new(next()?, next()?, next()?)?;
        if d.to_string() != s {
            return Err(Error::Date);
        }
        Ok(d)
    }
}
#[derive(Default, Clone)]
pub struct Calendar {
    pub holidays: BTreeSet<Date>,
}
#[derive(Clone, Copy, Debug)]
pub enum Roll {
    None,
    Following,
    ModifiedFollowing,
    Preceding,
    ModifiedPreceding,
}
impl Calendar {
    pub fn business(&self, d: Date) -> bool {
        d.serial() % 7 < 5 && !self.holidays.contains(&d)
    }
    pub fn shift(&self, mut d: Date, n: i32) -> Result<Date> {
        for _ in 0..n.unsigned_abs() {
            loop {
                d = d.step(n > 0)?;
                if self.business(d) {
                    break;
                }
            }
        }
        Ok(d)
    }
    pub fn roll(&self, d: Date, r: Roll) -> Result<Date> {
        use Roll::*;
        if self.business(d) || matches!(r, None) {
            return Ok(d);
        }
        let n = if matches!(r, Following | ModifiedFollowing) {
            1
        } else {
            -1
        };
        let a = self.shift(d, n)?;
        if (a.0, a.1) != (d.0, d.1) && matches!(r, ModifiedFollowing | ModifiedPreceding) {
            self.shift(d, -n)
        } else {
            Ok(a)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Basis {
    Icma,
    Isda,
    Us30,
    E30,
    Isda30,
    Act360,
    Act365F,
}
#[derive(Clone, Copy, Debug)]
pub enum Stub {
    ShortFirst,
    LongFirst,
    ShortLast,
    LongLast,
    /// Unadjusted coupon dates bounding the regular interior grid.
    Both {
        first: Date,
        penultimate: Date,
    },
}
#[derive(Clone, Copy, Debug)]
pub struct Schedule {
    pub issue: Date,
    pub maturity: Date,
    pub frequency: u8,
    pub stub: Stub,
    pub eom: bool,
    pub basis: Basis,
    pub roll: Roll,
    pub ex_days: u16,
}
#[derive(Debug)]
pub struct Period {
    pub start: Date,
    pub end: Date,
    pub payment: Date,
    pub ex: Date,
    refs: [Date; 3],
    ref_count: usize,
    freq: u8,
    terminal: bool,
}
impl Period {
    pub fn fraction(&self, a: Date, b: Date, basis: Basis) -> Result<f64> {
        if a < self.start || b > self.end || a > b {
            return Err(Error::Schedule);
        }
        if a == b {
            return Ok(0.);
        }
        let n = a.until(b) as f64;
        use Basis::*;
        Ok(match basis {
            Act360 => n / 360.,
            Act365F => n / 365.,
            Icma => {
                self.refs[..self.ref_count]
                    .windows(2)
                    .map(|w| a.max(w[0]).until(b.min(w[1])).max(0) as f64 / w[0].until(w[1]) as f64)
                    .sum::<f64>()
                    / self.freq as f64
            }
            Isda => {
                let mut x = a;
                let mut total = Sum::default();
                while x < b {
                    let y = if x.0 == b.0 { b } else { Date(x.0 + 1, 1, 1) };
                    total.add(x.until(y) as f64 / (337 + days(x.0, 2)) as f64);
                    x = y;
                }
                total.get()
            }
            _ => {
                let mut x = a.2.min(30);
                let mut y = b.2.min(30);
                let feb = |d: Date| d.1 == 2 && d.eom();
                if basis == Us30 {
                    if feb(a) {
                        x = 30
                    }
                    if feb(a) && feb(b) {
                        y = 30
                    } else if x < 30 {
                        y = b.2
                    }
                } else if basis == Isda30 {
                    if feb(a) {
                        x = 30
                    }
                    if feb(b) && !(self.terminal && b == self.end) {
                        y = 30
                    }
                }
                ((b.0 - a.0) * 360 + (b.1 - a.1) * 30 + y - x) as f64 / 360.
            }
        })
    }
}
impl Schedule {
    pub fn periods(self, cal: &Calendar) -> Result<Vec<Period>> {
        use Stub::*;
        if self.issue >= self.maturity || self.frequency == 0 || 12 % self.frequency != 0 {
            return Err(Error::Schedule);
        }
        let step = 12 / i32::from(self.frequency);
        let (grid, merge_first, merge_last) = if let Both { first, penultimate } = self.stub {
            if first <= self.issue || penultimate < first || penultimate >= self.maturity {
                return Err(Error::Schedule);
            }
            let span = 12 * (penultimate.0 - first.0) + penultimate.1 - first.1;
            if span % step != 0 {
                return Err(Error::Schedule);
            }
            let count = span / step;
            // Anchor on the longer day to retain the roll through February.
            let (anchor, offset) = if first.2 >= penultimate.2 {
                (first, 0)
            } else {
                (penultimate, count)
            };
            let at = |k| anchor.months((k - offset) * step, self.eom);
            if at(0)? != first || at(count)? != penultimate {
                return Err(Error::Schedule);
            }
            let left = at(-1)? > self.issue;
            let right = at(count + 1)? < self.maturity;
            let start = -1 - i32::from(left);
            let end = count + 1 + i32::from(right);
            if at(start)? > self.issue || at(end)? < self.maturity {
                return Err(Error::Schedule);
            }
            (
                (start..=end).map(at).collect::<Result<Vec<_>>>()?,
                left,
                right,
            )
        } else {
            let front = matches!(self.stub, ShortFirst | LongFirst);
            let (anchor, limit, sign) = if front {
                (self.maturity, self.issue, -1)
            } else {
                (self.issue, self.maturity, 1)
            };
            if self.eom && !anchor.eom() {
                return Err(Error::Schedule);
            }
            let mut grid = vec![anchor];
            let mut k = 1;
            let irregular = loop {
                let d = anchor.months(sign * k * step, self.eom)?;
                grid.push(d);
                if (front && d <= limit) || (!front && d >= limit) {
                    break d != limit;
                }
                k += 1;
            };
            if front {
                grid.reverse()
            }
            (
                grid,
                irregular && matches!(self.stub, LongFirst),
                irregular && matches!(self.stub, LongLast),
            )
        };
        let mut result: Vec<Period> = Vec::with_capacity(grid.len() - 1);
        let mut i = 0;
        while i + 1 < grid.len() {
            let merge =
                grid.len() > 2 && ((merge_first && i == 0) || (merge_last && i + 3 == grid.len()));
            let j = i + 1 + usize::from(merge);
            let start = self.issue.max(grid[i]);
            let end = self.maturity.min(grid[j]);
            let payment = cal.roll(end, self.roll)?;
            let ex = cal.shift(payment, -i32::from(self.ex_days))?;
            if payment <= start || ex < start || result.last().is_some_and(|p| p.payment >= payment)
            {
                return Err(Error::Schedule);
            }
            result.push(Period {
                start,
                end,
                payment,
                ex,
                refs: [grid[i], grid[i + 1], grid[j]],
                ref_count: j - i + 1,
                freq: self.frequency,
                terminal: end == self.maturity,
            });
            i = j;
        }
        Ok(result)
    }
}
