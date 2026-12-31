# Federal Reserve nominal Treasury par curves

VERIFIED 2026-12-30 against the staged archive and the [Board of Governors nominal yield curve description](https://www.federalreserve.gov/data/nominal-yield-curve.htm). The [GSW CSV download](https://www.federalreserve.gov/data/yield-curve-tables/feds200628.csv) is revised over time. Vintage here means the staged snapshot ending 2026-12-18. An upstream download timestamp was unavailable. These are staff estimates for hypothetical securities, not an official statistical release or trade prices.

| Artifact | Data rows | Columns | SHA-256 |
| --- | ---: | ---: | --- |
| Staged `feds200628.csv.gz` | 17,093 | 100 | `7bef895bfc687ab9ac9c801cc6548c934a184d08b7abc4a662ec8e9199eaa0e5` |
| [gsw-par.csv.gz](gsw-par.csv.gz) | 17,093 | 31 | `964d854e1e3b069be2c9801bf423502c996f76a0999c4c70f645c06d1a87ee1e` |
| Decompressed extract | 17,093 | 31 | `c642ce175e3b96f6bed2f184a17c693e6779313eeda33e87a725d91e74507b2b` |

Skip the nine preamble lines. Keep the header and every row from 1961-06-14 through 2026-12-18 in source order. Select `Date` and `SVENPY01` through `SVENPY30` (coupon-equivalent annual percent at integer years). Preserve decimal strings and `NA` exactly. Write UTF-8 CSV with LF including final newline and gzip with Python 3.12 gzip.compress, mtime=0. No imputation. There are 383,792 observed yields and 751 entirely missing dates. The first observation at each tenor initializes the prior coupon, leaving 383,762 repricings.
