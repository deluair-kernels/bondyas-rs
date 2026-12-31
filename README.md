# bondyas-rs

Compute a bond's payment schedule, reconcile clean and dirty prices, and measure yield and curve sensitivity. The Rust library uses only the standard library. The CLI covers fixed coupons. Neither needs a market-data connection.

## Quickstart

Use stable Rust with edition 2024 support. From the repository root, price a 5% semiannual bond at a nominal annual yield of 3.7%, then solve for yield from the resulting clean price.

```sh
cargo build --release --locked
target/release/bondyas price 2020-01-01 2030-01-01 2020-03-17 0.05 2 0.037
target/release/bondyas yield 2020-01-01 2030-01-01 2020-03-17 0.05 2 110.59121563079731
```

Arguments after the mode are issue, maturity, settlement, annual coupon, frequency and yield or clean price. Output starts with a CSV quote followed by a separate CSV payment table. The example has 1.043956 accrued and 111.635172 dirty per 100, rounded to six decimals. The CLI uses ACT/ACT ICMA, a short first stub if needed, unadjusted payment dates and no ex-dividend period.

## Library

Add `bondyas-core` as a path dependency. Construct `Schedule`, `Calendar` and `Bond`, then reuse `bond.cashflows(settlement)?` across quotes. See the [executable examples in the tests](crates/bondyas-core/tests/engine.rs) and [pricing loop](crates/bondyas-core/examples/measure.rs).

| Operation | Convention |
| --- | --- |
| `Schedule::periods`, `Period::fraction` | ACT/ACT ICMA with quasi-coupons, ACT/ACT ISDA, US 30/360 with February adjustment, 30E/360, 30E/360 ISDA with maturity exception, ACT/360, ACT/365F |
| `Bond::cashflows` | Fixed, steps effective at accrual starts, principal sinking at period ends, automatic final repayment. All amounts per original 100. |
| `Rfr::interest` | SOFR and €STR use 360, SONIA uses 365. Lookback and lockout count business days. Observation shift changes weights. Margin accrues simply. |
| `Inflation::ratio` | Monthly series keyed by the first day, three-month lag, daily linear interpolation. TIPS and OAT€i floor final principal at par. Three-month UK linkers have no floor here. |
| `dirty`, `risk`, `ytm`, `worst` | Periodic yield, clean and dirty price, Macaulay and modified duration in years, convexity in years squared, positive first-order DV01 per 100. Worst includes maturity and calls, with optional put scenarios. |
| `pv`, `z_spread`, `spreads` | Linear interpolation with flat endpoints. G and I subtract comparable nominal government and swap yields at remaining maturity. Z shifts continuous zero rates. |
| `discount_margin` | Reset-by-reset discounting with supplied simple forwards and accrual fractions, including the first remaining fraction. |
| `krd`, `horizon` | Eleven caller-selected linear key shocks. Carry includes interim cash and simple funding at frozen cash-flow rates. Roll reprices remaining cash at shorter tenors on the unchanged curve. |

Rates, spreads and margins are annual decimals. Multiply spreads by 10,000 for basis points. Supply holidays explicitly in addition to Saturday and Sunday. Following, preceding and both modified rolls move payments only. Ex-dividend dates count back from payment. Settlement on payment excludes that payment. A detached coupon reduces accrued interest and leaves principal payable.

## Same-host measurements

[Raw samples, checksums, versions and parity errors](benchmarks/results.json) from one arm64 Darwin host. Each row reports the median of seven timed batches after one warmup. Each batch uses 50,000 yields or prices and one prebuilt 20-payment schedule. Timings exclude setup, process startup, parsing and schedule generation.

| Dirty pricing | Median ms |
| --- | ---: |
| Rust | 2.784333 |
| Clang | 2.141000 |
| NumPy | 2.326916 |

| Clean price to yield | Median ms |
| --- | ---: |
| Rust YTM | 18.898542 |
| SciPy YTM | 30.299708 |

Clang and vectorized NumPy priced faster here. Rust's safeguarded log-price solver finished ahead of vectorized SciPy Newton with separate price and derivative evaluations. The C comparison uses Clang `-O3 -ffp-contract=off` and compensated pricing. Rust uses release optimization. R and Stata were unavailable. These measurements do not establish throughput on a portfolio of distinct securities.

## Verification

Install Rust with Clippy and rustfmt, Clang, Python 3 and uv. The first run may download pinned Python packages. All checks run locally.

```sh
bash scripts/verify.sh
# Replace the timing receipt on this machine
bash scripts/verify.sh --measure
```

After remeasurement update both tables and run verification again. The ordinary check preserves the receipt, checks the medians, and compares prices, risk, yields and schedule rows to NumPy and SciPy at three settlement dates and five yields. The independent yield reference uses Brent's method.

## Scope and limits

- No Bloomberg terminal comparison has been performed. Verify security-specific terms against the prospectus before relying on a quote.
- One regular anchor with a short or long stub at either end. Frequency must divide 12. EOM requires a month-end anchor. No simultaneous irregular first and last periods. Payment and accrual calendars share one holiday set.
- Street time uses ICMA coupon fractions even when coupon amounts use another basis. Yield compounds at coupon frequency through the last period. There is no special final-period simple-yield override. Curve time uses ACT/365F to actual payment.
- Supply all required fixings, forecasts and index levels. Shifted overnight periods require business-day boundaries. Linker prices use projected nominal flows. TIPS rounds reference CPI and ratio to five places, UK rounds the ratio, and OAT€i retains full precision. Issue-specific rounding and real-yield quoting require separate reconciliation.
- Exercise scenarios replace principal at an existing payment date with the exercise price per 100 outstanding. No off-cycle exercise, option model or notice-period logic. Inverse pricing requires nonnegative net flows.
- Asset swaps assume a single discount curve and a supplied floating annuity per unit. Par spread equals discounted bond value less dirty price divided by 100 times the annuity. Proceeds spread scales this by 100 divided by dirty price. Use the appropriate notional schedule for amortization.
- Horizon cash is held without reinvestment. The model does not forecast defaults, future changes in rates or future exercise.

[Convention references and verification record](docs/CODEBASE_LEDGER.md) · [MIT license](LICENSE)
