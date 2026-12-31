# bondyas-rs

Compute a bond's payment schedule, reconcile clean and dirty prices, and measure yield and curve sensitivity. The Rust library uses only the standard library. The CLI prices dated fixed-rate bonds and replays historical par curves from CSV or JSON. Both work offline once built.

## Quickstart

Use current stable Rust. From the repository root, price a 5% semiannual bond at a nominal annual yield of 3.7%, then solve for yield from the resulting clean price.

```sh
cargo build --release --locked
target/release/bondyas price 2020-01-01 2030-01-01 2020-03-17 0.05 2 0.037
target/release/bondyas yield 2020-01-01 2030-01-01 2020-03-17 0.05 2 110.59121563079731
```

Arguments after the mode are issue, maturity, settlement, annual coupon, frequency and yield or clean price. Output starts with a CSV quote followed by a separate CSV payment table. The example has 1.043956 accrued and 111.635172 dirty per 100, rounded to six decimals. The CLI uses ACT/ACT ICMA, a short first stub if needed, unadjusted payment dates and no ex-dividend period.

For a single remaining payment, use `simple-price` or `simple-yield` with the same arguments. Simple pricing divides the payment by `1 + yield × remaining ICMA years`. Both modes reject multiple payments.

### Historical repricing

```sh
target/release/bondyas history data/gsw-par.csv.gz > target/repriced.csv
```

Supply a header-first CSV or an array of JSON objects with `Date` (ISO) and one or more of `SVENPY01` through `SVENPY30` in **annual percent**. Both formats accept gzip with a `.gz` suffix. Use `.json` or `.json.gz` for JSON. Empty fields, `NA`, `N/A`, `NaN`, `null` and `.` are missing. In JSON, use null or a quoted missing marker. Dates must increase strictly. Negative par coupons, infinite values and malformed numbers stop processing.

For each tenor the previous observed par yield becomes the annual coupon. The next observed yield prices that coupon at the same remaining tenor with semiannual payments, principal 100 and zero accrued. Missing dates create no trades. Output lists both observation dates, years, coupon, yield, dirty price and recovered YTM. Output rates are decimals. This measures the price effect of a rate move at constant maturity. It omits aging, coupon income and financing.

## Library

Add `bondyas-core` as a path dependency. Construct `Schedule`, `Calendar` and `Bond`, then reuse `bond.cashflows(settlement)?` across quotes. See the [executable examples in the tests](crates/bondyas-core/tests/engine.rs) and [batch benchmark](crates/bondyas-core/examples/measure.rs).

| Operation | Convention |
| --- | --- |
| `Schedule::periods`, `Period::fraction` | ACT/ACT ICMA with quasi-coupons, ACT/ACT ISDA, US 30/360 with February adjustment, 30E/360, 30E/360 ISDA with maturity exception, ACT/360, ACT/365F |
| `Bullets::prices`, `Bullets::yields` | Equal remaining semiannual period counts, on a coupon date. Caller-supplied output slices. Use dated cash flows for stubs and accrued interest. |
| `Bond::cashflows` | Fixed, steps effective at accrual starts, principal sinking at period ends, automatic final repayment. All amounts per original 100. |
| `Rfr::interest` | SOFR and €STR use 360, SONIA uses 365. Lookback and lockout count business days. Observation shift changes weights. Margin accrues simply. |
| `Inflation::ratio` | Monthly series keyed by the first day, three-month lag, daily linear interpolation. TIPS and OAT€i floor final principal at par. Three-month UK linkers have no floor here. |
| `dirty`, `risk`, `ytm`, `worst` | Periodic yield, clean and dirty price, Macaulay and modified duration in years, convexity in years squared, positive first-order DV01 per 100. Worst includes maturity and calls, with optional put scenarios. |
| `pv`, `z_spread`, `spreads` | Linear interpolation with flat endpoints. G and I subtract comparable nominal government and swap yields at remaining maturity. Z shifts continuous zero rates. |
| `discount_margin` | Reset-by-reset discounting with supplied simple forwards and accrual fractions, including the first remaining fraction. |
| `krd`, `horizon` | Eleven caller-selected linear key shocks. Carry includes interim cash and simple funding at frozen cash-flow rates. Roll reprices remaining cash at shorter tenors on the unchanged curve. |

Rates, spreads and margins are annual decimals. Multiply spreads by 10,000 for basis points. Supply holidays explicitly in addition to Saturday and Sunday. Following, preceding and both modified rolls move payments only. Ex-dividend dates count back from payment. Settlement on payment excludes that payment. A detached coupon reduces accrued interest and leaves principal payable.

## Historical Treasury par yields

The [Federal Reserve nominal yield curve](https://www.federalreserve.gov/data/nominal-yield-curve.htm) contains fitted yields on hypothetical Treasury securities. The [archived extract and provenance](data/MANIFEST.md) cover 1961-06-14 through 2026-12-18. The 30-year series starts in 1985, so its high excludes the 1981 peak visible at shorter tenors. The table rounds annual percentages to four decimal places.

<!-- measurement:start -->

| Tenor | Quotes | First date | Low (%) | Low date | High (%) | High date | 2026-12-18 (%) |
| ---: | ---: | --- | ---: | --- | ---: | --- | ---: |
| 1y | 16,342 | 1961-06-14 | 0.0554 | 2021-05-24 | 17.1597 | 1981-09-08 | 4.7665 |
| 2y | 16,342 | 1961-06-14 | 0.1020 | 2021-02-05 | 16.6150 | 1981-09-09 | 4.7713 |
| 5y | 16,342 | 1961-06-14 | 0.2216 | 2020-08-04 | 15.8834 | 1981-09-30 | 4.8436 |
| 10y | 13,806 | 1971-08-16 | 0.5159 | 2020-08-04 | 15.6572 | 1981-09-29 | 5.0447 |
| 30y | 10,252 | 1985-11-25 | 1.1989 | 2020-03-09 | 10.4089 | 1987-10-16 | 5.4514 |

## Same-host kernel measurements

| Kernel | Engine | Median ms | Rust speedup | Max absolute error | Max difference vs Rust |
| --- | --- | ---: | ---: | ---: | ---: |
| Dirty price | Rust | 0.143417 | 1.00× | 4.263e-13 | 0.000e+00 |
| Dirty price | Clang | 0.156000 | 1.09× | 4.263e-13 | 0.000e+00 |
| Dirty price | NumPy (1 worker) | 2.119583 | 14.78× | 5.826e-13 | 8.384e-13 |
| Dirty price | NumPy (6 workers) | 0.667583 | 4.65× | 5.826e-13 | 8.384e-13 |
| YTM | Rust | 0.641000 | 1.00× | 4.052e-15 | 0.000e+00 |
| YTM | Clang | 0.732000 | 1.14× | 4.052e-15 | 0.000e+00 |
| YTM | SciPy (1 worker) | 28.125791 | 43.88× | 5.204e-16 | 4.108e-15 |
| YTM | SciPy (6 workers) | 7.763208 | 12.11× | 5.551e-16 | 4.108e-15 |

<!-- measurement:end -->

The [measurement receipt](benchmarks/results.json) records hardware, tool versions, flags, data hashes, all samples and mean checksums. Each median covers nine in-process batches after one warmup. Every batch processes all 383,762 tenor pairs across 30 maturities. The speedup column divides the comparison time by Rust time. Startup, data loading, schedule construction, worker creation and output serialization are excluded. Dispatch and synchronization are timed. Sub-millisecond timings are sensitive to scheduling.

- Rust and Clang each use six persistent workers, the same round-robin tenor assignment and preallocated columns. Both build for the host CPU at optimization level 3. Eight quotes share a discount-factor and annuity recurrence. Three Newton updates are followed by repricing and a bracketed fallback. The C implementation uses pthreads and disables implicit floating-point contraction.
- Python uses vectorized NumPy powers and SciPy Newton with the analytic slope. The six-worker runs split the arrays into equal ranges. No BLAS thread pool is needed. Rscript and Stata were unavailable on the measurement host.
- An independent sum over every discounted payment supplies both the price reference and the inverse inputs. Yield errors use the published yield converted to a decimal. Verification checks every result and the absolute difference of the means against `1e-10`. The CLI additionally solves from its own prices. These timings cover regular bullets only.

## Local verification

Install Rust with Clippy and rustfmt, Clang, and Python 3.11+. Provide NumPy and SciPy on the active Python path or install uv to resolve them. Verification uses the locked Cargo cache. No hosted CI runs.

```sh
cargo fetch --locked
./scripts/verify.sh
# Refresh the receipt and both tables on this host
./scripts/verify.sh --measure
```

The ordinary run preserves the receipt. It checks formatting, lint, release builds and tests, dated CLI prices, risk, Brent roots, payment rows, historical ingestion, cross-engine parity and the recorded tables.

## Scope and limits

- No Bloomberg terminal comparison has been performed. Verify security-specific terms against the prospectus before relying on a quote.
- Frequency must divide 12. EOM requires month-end anchors. Choose a short or long stub at either end or use `Stub::Both { first, penultimate }` for two irregular ends on one regular interior grid. Each stub can span at most two reference periods. Coincident rolled payments are rejected. Payment and accrual calendars share one holiday set.
- Street time uses ICMA coupon fractions even when coupon amounts use another basis. Periodic yield compounds through the last period unless the separate single-payment simple quote is selected. Curve time uses ACT/365F to actual payment.
- Supply all required fixings, forecasts and index levels. Shifted overnight periods require business-day boundaries. Linker prices use projected nominal flows. TIPS rounds reference CPI and ratio to five places, UK rounds the ratio, and OAT€i retains full precision. Issue-specific rounding and real-yield quoting require separate reconciliation.
- Exercise replaces principal at an existing payment date with a nominal strike per 100 outstanding. Supply any index adjustment in the strike. No off-cycle exercise, option model or notice-period logic. Inverse pricing requires nonnegative net flows.
- Asset swaps assume a single discount curve and a supplied floating annuity per unit. Par spread equals discounted bond value less dirty price divided by 100 times the annuity. Proceeds spread scales this by 100 divided by dirty price. Use the appropriate notional schedule for amortization.
- Horizon cash is held without reinvestment. The model does not forecast defaults, future changes in rates or future exercise.

[Convention references and verification record](docs/CODEBASE_LEDGER.md) · [MIT license](LICENSE)
