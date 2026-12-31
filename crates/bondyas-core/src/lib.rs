#![forbid(unsafe_code)]
mod batch;
pub use batch::*;
mod bond;
mod dates;
mod pricing;
pub use bond::*;
pub use dates::*;
pub use pricing::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Date,
    Schedule,
    Terms,
    MissingRate(Date),
    MissingIndex(Date),
    Curve,
    Domain,
    NoRoot,
    AmbiguousYield,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
fn finite(x: f64) -> Result<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(Error::Domain)
    }
}
#[derive(Default)]
struct Sum(f64, f64);
impl Sum {
    fn add(&mut self, x: f64) {
        let t = self.0 + x;
        self.1 += if self.0.abs() >= x.abs() {
            (self.0 - t) + x
        } else {
            (x - t) + self.0
        };
        self.0 = t;
    }
    fn get(self) -> f64 {
        self.0 + self.1
    }
}
