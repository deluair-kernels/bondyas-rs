"""Cross-check the fixed-rate CLI and optionally measure the pricing kernel."""
import datetime as dt
import json
import math
import platform
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import scipy
from scipy.optimize import brentq, newton


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def quote(mode, settlement, value):
    lines = output(
        "target/release/bondyas", mode, "2020-01-01", "2030-01-01",
        settlement, "0.05", "2", str(value),
    ).splitlines()
    return np.array(lines[1].split(","), dtype=float), lines[3:]


def parity():
    maxima = np.zeros(8)
    for date in ("2020-01-01", "2020-03-17", "2020-06-30"):
        days = (dt.date.fromisoformat(date) - dt.date(2020, 1, 1)).days
        accrued = 2.5 * days / 182
        periods = np.arange(1, 21) - days / 182
        amounts = np.full(20, 2.5)
        amounts[-1] += 100

        def price(rate):
            return float(np.sum(amounts / (1 + rate / 2) ** periods))

        for y in (-0.05, 0, 0.037, 0.05, 0.20):
            dirty = price(y)
            clean = dirty - accrued
            root = brentq(lambda r: price(r) - dirty, -0.5, 1, xtol=1e-15)
            pv = amounts / (1 + y / 2) ** periods
            mac = np.dot(periods, pv) / (2 * dirty)
            mod = mac / (1 + y / 2)
            conv = np.dot(periods * (periods + 1), pv) / (dirty * (2 + y) ** 2)
            expected = [root, clean, dirty, accrued, mac, mod, conv, mod * dirty / 10000]
            for mode, value in (("price", y), ("yield", clean)):
                actual, rows = quote(mode, date, value)
                np.testing.assert_allclose(actual, expected, rtol=2e-12, atol=2e-12)
                maxima = np.maximum(maxima, abs(actual - expected))
                if len(rows) != 20:
                    raise ValueError("schedule length")
                for i, row in enumerate(rows):
                    pay, *fields = row.split(",")
                    if pay != f"{2020 + (i+1)//2}-{7 if i%2 == 0 else 1:02}-01":
                        raise ValueError(pay)
                    np.testing.assert_allclose(
                        np.array(fields, float), [2.5, 100 * (i == 19), periods[i]/2],
                        rtol=1e-14, atol=1e-14,
                    )
    names = "yield clean dirty accrued macaulay modified convexity dv01".split()
    return dict(zip(names, maxima.tolist()))


def measure():
    rates = np.arange(50000) * 0.000002 - 0.01
    years = np.arange(1, 21) / 2
    cash = np.full(20, 2.5)
    cash[-1] += 100
    records = {}

    def record(name, samples):
        for _, total in samples:
            if not math.isclose(total, reference, rel_tol=2e-13):
                raise ValueError((name, total, reference))
        times = [row[0] for row in samples[1:]]
        records[name] = dict(ns=times, median_ns=statistics.median(times),
                             checksum=samples[-1][1])

    reference = float(np.sum(cash / (1 + rates[:, None] / 2) ** (2 * years)))
    for name, exe in (("Rust", "target/release/examples/measure"),
                      ("Clang", "target/price-c")):
        samples = [line.split() for line in output(exe).splitlines()]
        if name == "Rust":
            yields = [(int(ns), float(total)) for ns, total in samples[8:]]
        record(name, [(int(ns), float(total)) for ns, total in samples[:8]])
    samples = []
    for _ in range(8):
        start = time.perf_counter_ns()
        prices = np.sum(cash * np.exp(-2 * np.log1p(rates[:, None] / 2) * years), axis=1)
        total = float(prices.sum())
        samples.append((time.perf_counter_ns() - start, total))
    record("NumPy", samples)
    reference = float(rates.sum())
    record("Rust YTM", yields)

    def residual(y):
        return (cash * np.exp(-2 * np.log1p(y[:, None] / 2) * years)).sum(axis=1) - prices

    def slope(y):
        pv = cash * np.exp(-2 * np.log1p(y[:, None] / 2) * years)
        return -(pv * years).sum(axis=1) / (1 + y / 2)

    initial = np.full_like(rates, 0.04)
    samples = []
    for _ in range(8):
        start = time.perf_counter_ns()
        solved = newton(residual, initial, fprime=slope, tol=2e-14)
        total = float(solved.sum())
        samples.append((time.perf_counter_ns() - start, total))
        np.testing.assert_allclose(solved, rates, atol=2e-14, rtol=0)
    record("SciPy YTM", samples)
    return records


errors = parity()
print("maximum absolute errors", errors)
receipt = Path("benchmarks/results.json")
if sys.argv[1:] == ["--measure"]:
    result = {
        "utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "host": [platform.system(), platform.release(), platform.machine()],
        "rust": output("rustc", "-V"),
        "clang": output("clang", "--version").splitlines()[0],
        "python": platform.python_version(), "numpy": np.__version__,
        "scipy": scipy.__version__, "parity_max_abs": errors,
        "other_executables_on_path": [p for p in ("R", "Rscript", "stata", "stata-mp", "stata-se") if shutil.which(p)],
        "workload": "50000 dirty prices or yield inversions, 20 prebuilt flows, one warmup discarded",
        "results": measure(),
    }
    receipt.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n")
else:
    readme = Path("README.md").read_text()
    for name, data in json.loads(receipt.read_text())["results"].items():
        median = statistics.median(data["ns"])
        if median != data["median_ns"] or f"| {name} | {median/1e6:.6f} |" not in readme:
            raise ValueError("benchmark table mismatch")
