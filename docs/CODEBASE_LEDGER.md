# Codebase ledger

## 2026-12-30 (New York)

Initial local implementation, superseded by the v2 entry below. The benchmark receipt records UTC.

- `dates.rs` keeps unadjusted accrual boundaries separate from payment and ex dates. Anchored month offsets prevent cumulative clipping. Long stubs preserve the internal ICMA reference date.
- `bond.rs` consumes caller-owned holiday, coupon, principal, overnight and monthly index data. The engine has no bundled market data or network access.
- `pricing.rs` separates street coupon time from ACT/365F discount time. Neumaier sums accumulate present values and risk moments. Yield and Z inversion use bracketed Newton steps in continuous rate space. Discount margin uses bisection.
- `bondyas-cli` accepts fixed-rate inputs. `benchmarks/check.py` compares both CLI directions with independent NumPy powers and SciPy Brent roots. The Rust and C pricing loops share the same deterministic rate grid.

### VERIFIED locally

Release tests cover leap boundaries, holiday rolls, all seven bases, four stub choices, ex-dividend sinking payments, coupon steps, overnight weights, lockout, lagged inflation, yield inversion, exercise, discount margin, spreads, horizon reconciliation, key shocks and invalid inputs. Each analytic key exposure is compared against symmetric curve repricing. The [measurement receipt](../benchmarks/results.json) records same-host samples and maximum absolute errors. No vendor prices were used.

### VERIFIED convention references, accessed 2026-12-30

- [US Treasury, 31 CFR Part 356, Appendix B, page 27](https://www.treasurydirect.gov/files/laws-and-regulations/auction-regulations-uoc/31-cfr-part-356.pdf#page=27). The April 1996 test reproduces the April 16 index ratio of 1.00011 against the April 15 base of 154.63333.
- [Agence France Trésor, FR0014008181](https://www.aft.gouv.fr/en/titre/fr0014008181). Redemption floor at par for the referenced OAT€i.
- [UK Debt Management Office, yield equations](https://www.dmo.gov.uk/media/334d05fo/yldeqns_v4.pdf#page=25). Three-month gilt index ratio rounding.
- [OpenGamma Strata conventions](https://strata.opengamma.io/day_counts/). Reference implementation terminology for day counts. No Strata dependency.

### COULD NOT CONFIRM

High priority for trading use. Bloomberg parity, instrument-specific rounding and market-specific settlement overrides remain unverified. Calendar completeness and forward data quality depend on the caller. The initial benchmark covered a single regular fixed-rate bond.

## 2026-12-30 (New York), v2

### VERIFIED, historical inputs and benchmark

- Compared all 17,093 rows of the 31-column [extract](../data/MANIFEST.md) with the original 100-column archive by exact field equality. Verified the hash of each artifact and recomputed the extrema and dates separately from the staged source. The [Federal Reserve](https://www.federalreserve.gov/data/nominal-yield-curve.htm) describes fitted nominal Treasury yields. The archive preamble identifies SVENPY as coupon-equivalent par yields.
- The old generated rate grid and one-sided C comparison are retired. The [receipt](../benchmarks/results.json) covers 383,762 same-tenor changes across 30 maturities. Each coupon comes from the prior nonmissing quote. No aging or imputation. The CLI reads header-first CSV and JSON arrays, including gzip. The core has no third-party dependencies.
- The [local gate](../scripts/verify.sh) compares every historical CLI output with the source and direct discounted sums. Rust and C use identical packed inputs, six workers and native CPU compilation. The independent vectorized Python calculations use one and six workers. Maximum pairwise difference against Rust was below 1e-10 for each engine. No regression or curve fitting is performed, so rank diagnostics and regression covariance estimators do not apply.
- The recorded Rust speedup over six-worker NumPy for price was 4.65×, below the 10× goal. Rscript and Stata were absent. These are kernel measurements for coupon-date semiannual bullets. They exclude file handling, schedule generation and startup.

### VERIFIED, resolved issues and methods

- The original preceding-roll skip dropped time to an unpaid period. With settlement on 2024-03-29 and an unadjusted 2024-03-31 boundary, the next semiannual street time now includes 2/366 plus 1/2 year. A following roll of 2024-03-30 onto an existing 2024-04-01 payment returns a schedule error. Exercise search requires strictly increasing dates.
- Stub::Both builds one anchored grid and retains the intermediate quasi-date on either long end. Independently checked the EOM schedule from 2022-11-30 to 2026-03-31 with regular coupons from 2023-08-31 through 2025-08-31. First and last fractions were 0.5 + 90/362 and 0.5 + 31/368. Period references are stored inline. Overnight accrual streams fixing dates with a fixed lockout boundary.
- A 30-year monthly 1.5% bullet priced at 99 with flat 1% forwards and 1/12 accruals exposed accumulated discount-product error. Compensated log accumulation and an expanding upper bracket recovered a margin within 1e-15 of a separate SciPy Brent solve. Curve PV rejects nonfinite spreads. KRD uses one discount pass. Yield and exercise inversion borrow cash flows.
- Checked single-payment simple quotes in both directions for the README bond settling 2029-10-01. Its remaining ICMA time was 0.25 and a 3.7% yield gave dirty 101.56056477582364. Checked batch inversion at zero and negative yields and with a scalar tail.

### COULD NOT CONFIRM

Bloomberg output, individual issue overrides and historical calendar completeness remain unverified. The par-curve replay supplies no observed security prices, floating-rate resets, CPI forecasts or embedded option values. The source snapshot ends on 2026-12-18. Its exact upstream retrieval time is unavailable.
