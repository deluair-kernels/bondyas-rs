# Codebase ledger

## 2026-12-30 (New York)

Initial local implementation. The benchmark receipt records UTC.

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

High priority for trading use. Bloomberg parity, instrument-specific rounding and market-specific settlement overrides remain unverified. Calendar completeness and forward data quality depend on the caller. The public benchmark covers a regular fixed-rate bond only.
