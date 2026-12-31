"""Cross-check the fixed-rate CLI and optionally measure the pricing kernel."""

import datetime as dt
import gzip
import hashlib
import json
import math
import os
import platform
import shutil
import statistics
import struct
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import scipy
from scipy.optimize import brentq, newton


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def quote(mode, settlement, value):
    lines = output(
        "target/release/bondyas",
        mode,
        "2020-01-01",
        "2030-01-01",
        settlement,
        "0.05",
        "2",
        str(value),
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

        def price(rate, amounts=amounts, periods=periods):
            return float(np.sum(amounts / (1 + rate / 2) ** periods))

        for y in (-0.05, 0, 0.037, 0.05, 0.20):
            dirty = price(y)
            clean = dirty - accrued
            root = brentq(lambda r, dirty=dirty: price(r) - dirty, -0.5, 1, xtol=1e-15)
            pv = amounts / (1 + y / 2) ** periods
            mac = np.dot(periods, pv) / (2 * dirty)
            mod = mac / (1 + y / 2)
            conv = np.dot(periods * (periods + 1), pv) / (dirty * (2 + y) ** 2)
            expected = [
                root,
                clean,
                dirty,
                accrued,
                mac,
                mod,
                conv,
                mod * dirty / 10000,
            ]
            for mode, value in (("price", y), ("yield", clean)):
                actual, rows = quote(mode, date, value)
                np.testing.assert_allclose(actual, expected, rtol=2e-12, atol=2e-12)
                maxima = np.maximum(maxima, abs(actual - expected))
                if len(rows) != 20:
                    raise ValueError("schedule length")
                for i, row in enumerate(rows):
                    pay, *fields = row.split(",")
                    if pay != f"{2020 + (i + 1) // 2}-{7 if i % 2 == 0 else 1:02}-01":
                        raise ValueError(pay)
                    np.testing.assert_allclose(
                        np.array(fields, float),
                        [2.5, 100 * (i == 19), periods[i] / 2],
                        rtol=1e-14,
                        atol=1e-14,
                    )
    names = [
        "yield",
        "clean",
        "dirty",
        "accrued",
        "macaulay",
        "modified",
        "convexity",
        "dv01",
    ]
    return dict(zip(names, maxima.tolist()))


DATA = Path("data/gsw-par.csv.gz")
RECEIPT = Path("benchmarks/results.json")
LIMIT = 1e-10
KERNELS = ("Dirty price", "YTM")


def engines(i):
    name = ("NumPy", "SciPy")[i]
    return ("Rust", "Clang", name + " (1 worker)", name + " (6 workers)")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def load():
    raw = DATA.read_bytes()
    csv = gzip.decompress(raw)
    hashes = {"gzip": digest(raw), "csv": digest(csv)}
    manifest = Path("data/MANIFEST.md").read_text()
    if not all(h in manifest for h in hashes.values()):
        raise ValueError("data manifest mismatch")
    lines = csv.decode().splitlines()
    assert lines[0].split(",") == ["Date"] + [f"SVENPY{i:02}" for i in range(1, 31)]
    dates = np.array([s[:10] for s in lines[1:]], dtype="datetime64[D]")
    assert (np.diff(dates) > np.timedelta64(0, "D")).all()
    quotes = np.loadtxt((s[11:].replace("NA", "nan") for s in lines[1:]), delimiter=",")
    assert quotes.shape == (17093, 30)
    assert np.isfinite(quotes).sum() == 383792
    assert np.isnan(quotes).all(axis=1).sum() == 751
    blocks, findings = [], []
    for years, field in enumerate(quotes.T, 1):
        mask = np.isfinite(field)
        values, obs = field[mask], dates[mask]
        c, y = values[:-1] / 100, values[1:] / 100
        n = 2 * years
        # Independent direct sum of discounted coupons and principal.
        factors = (1 + y[:, None] / 2) ** -np.arange(1, n + 1)
        price = 50 * c * factors.sum(axis=1) + 100 * factors[:, -1]
        blocks.append((n, c, y, price, obs))
        if years in (1, 2, 5, 10, 30):
            findings.append(
                [
                    years,
                    len(values),
                    str(obs[0]),
                    float(values.min()),
                    str(obs[values.argmin()]),
                    float(values.max()),
                    str(obs[values.argmax()]),
                    float(values[-1]),
                ]
            )
    return blocks, findings, hashes


def verify_history(blocks):
    with subprocess.Popen(
        ["target/release/bondyas", "history", DATA], stdout=subprocess.PIPE
    ) as proc:
        assert next(proc.stdout).strip() == b"prior,date,years,coupon,yield,dirty,ytm"
        maxima = np.zeros(2)
        for n, c, y, price, dates in blocks:
            rows = [next(proc.stdout).split(b",") for _ in c]
            for i, row in enumerate(rows):
                if row[:3] != [
                    str(dates[i]).encode(),
                    str(dates[i + 1]).encode(),
                    str(n // 2).encode(),
                ]:
                    raise ValueError("misaligned history")
            rc, ry, rp, solved = np.asarray([r[3:] for r in rows], dtype=float).T
            np.testing.assert_array_equal(rc, c)
            np.testing.assert_array_equal(ry, y)
            maxima = np.maximum(
                maxima, [np.max(abs(rp - price)), np.max(abs(solved - y))]
            )
        if proc.stdout.read() or proc.wait() or not (maxima <= LIMIT).all():
            raise ValueError(f"historical output failed {maxima}")
    # Exercise JSON nulls and string missing markers with actual source rows.
    with gzip.open(DATA, "rt") as stream:
        next(stream)
        rows = [next(stream).split(",") for _ in range(3)]
    subset = [
        {"Date": row[0], "SVENPY01": float(row[1]), "SVENPY30": missing}
        for row, missing in zip(rows, [None, "NaN", "NA"])
    ]
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "extract.json"
        path.write_text(json.dumps(subset))
        result = output("target/release/bondyas", "history", path).splitlines()
        assert len(result) == 3
        np.testing.assert_allclose(
            [float(s.split(",")[5]) for s in result[1:]],
            blocks[0][3][:2],
            atol=LIMIT,
            rtol=0,
        )
    return maxima.tolist()


def native(exe, packed, result):
    samples = list(map(int, output(exe, packed, result).split()))
    if len(samples) != 20:
        raise ValueError("sample count")
    prices, yields = np.fromfile(result).reshape(2, -1)
    return [(samples[1:10], prices), (samples[11:], yields)]


def timed(fn):
    samples = []
    for _ in range(10):
        start = time.perf_counter_ns()
        values = fn()
        samples.append(time.perf_counter_ns() - start)
    return samples[1:], values


def measure(blocks):
    # Feed both native engines the same untimed, host-endian column buffers.
    with tempfile.TemporaryDirectory() as tmp:
        packed, result = Path(tmp) / "book", Path(tmp) / "out"
        with packed.open("wb") as f:
            f.write(struct.pack("Q", len(blocks)))
            for n, c, y, price, _ in blocks:
                f.write(struct.pack("QQ", n, c.size))
                for v in (c, y, price):
                    v.tofile(f)
        book_hash = digest(packed.read_bytes())
        rust = native("target/release/examples/measure", packed, result)
        clang = native("target/price-c", packed, result)

    c, y, target = (np.concatenate([b[i] for b in blocks]) for i in (1, 2, 3))
    periods = np.concatenate([np.full_like(b[1], b[0]) for b in blocks])

    def evaluate(group, inverse):
        coupons, rates, prices, n = group

        def dirty(r):
            return 100 * (1 + (coupons / r - 1) * (1 - (1 + r / 2) ** (-n)))

        def slope(r):
            df = (1 + r / 2) ** (-n)
            return 100 * (
                (coupons / r - 1) * n * df / (2 + r) - coupons * (1 - df) / (r * r)
            )

        if inverse:
            return newton(lambda r: dirty(r) - prices, coupons, fprime=slope, tol=2e-14)
        return dirty(rates)

    inputs = (c, y, target, periods)
    python = [
        timed(lambda: evaluate(inputs, False)),
        timed(lambda: evaluate(inputs, True)),
    ]
    groups = list(zip(*(np.array_split(column, 6) for column in inputs)))
    with ThreadPoolExecutor(6) as pool:

        def parallel(inverse):
            return list(pool.map(lambda group: evaluate(group, inverse), groups))

        threaded = [timed(lambda: parallel(False)), timed(lambda: parallel(True))]
    threaded = [(times, np.concatenate(arrays)) for times, arrays in threaded]
    records = {}
    for i, (kernel, reference) in enumerate(zip(KERNELS, (target, y))):
        records[kernel] = {}
        base = statistics.median(rust[i][0])
        for name, (times, values) in zip(
            engines(i), (rust[i], clang[i], python[i], threaded[i])
        ):
            if values.shape != reference.shape:
                raise ValueError(name)
            err = float(np.max(abs(values - reference)))
            diff = float(np.max(abs(values - rust[i][1])))
            checksum = math.fsum(values) / len(values)
            delta = abs(checksum - math.fsum(reference) / len(reference))
            if not all(v <= LIMIT for v in (err, diff, delta)):
                raise ValueError((kernel, name, err, diff, delta))
            median = statistics.median(times)
            records[kernel][name] = {
                "ns": times,
                "median_ms": median / 1e6,
                "rust_speedup": median / base,
                "mean": checksum,
                "mean_abs_diff": delta,
                "max_abs_error": err,
                "max_abs_vs_rust": diff,
            }
    return records, book_hash


def tables(data):
    lines = [
        "| Tenor | Quotes | First date | Low (%) | Low date | High (%) | High date | 2026-12-18 (%) |",
        "| ---: | ---: | --- | ---: | --- | ---: | --- | ---: |",
    ]
    for n, count, date, low, low_date, high, high_date, last in data["findings"]:
        lines.append(
            f"| {n}y | {count:,} | {date} | {low:.4f} | {low_date} | {high:.4f} | {high_date} | {last:.4f} |"
        )
    lines.extend(
        [
            "",
            "## Same-host kernel measurements",
            "",
            "| Kernel | Engine | Median ms | Rust speedup | Max absolute error | Max difference vs Rust |",
            "| --- | --- | ---: | ---: | ---: | ---: |",
        ]
    )
    for i, kernel in enumerate(KERNELS):
        records = data["results"][kernel]
        base = statistics.median(records["Rust"]["ns"])
        for name in engines(i):
            row = records[name]
            ns = row["ns"]
            median = statistics.median(ns)
            assert len(ns) == 9 and min(ns) > 0
            assert (
                median / 1e6 == row["median_ms"]
                and median / base == row["rust_speedup"]
            )
            assert all(
                0 <= row[k] <= LIMIT
                for k in ("max_abs_error", "max_abs_vs_rust", "mean_abs_diff")
            )
            lines.append(
                f"| {kernel} | {name} | {median / 1e6:.6f} | {median / base:.2f}× | "
                f"{row['max_abs_error']:.3e} | {row['max_abs_vs_rust']:.3e} |"
            )
    return "\n".join(lines)


def main():
    if sys.argv[1:] not in ([], ["--measure"]) or not __debug__:
        raise SystemExit("use check.py [--measure] with Python assertions enabled")
    errors = parity()
    blocks, findings, hashes = load()
    history = verify_history(blocks)
    print("CLI maximum absolute errors", errors, "history price, yield", history)
    records, book_hash = measure(blocks)
    current = {
        "data_sha256": hashes,
        "findings": findings,
        "rows": sum(len(b[1]) for b in blocks),
    }
    if sys.argv[1:]:
        data = dict(
            **current,
            utc=dt.datetime.now(dt.UTC).isoformat(),
            host=[platform.system(), platform.release(), platform.machine()],
            cpu=output("sysctl", "-n", "machdep.cpu.brand_string")
            if sys.platform == "darwin"
            else platform.processor(),
            logical_cpus=os.cpu_count(),
            memory_bytes=os.sysconf("SC_PHYS_PAGES") * os.sysconf("SC_PAGE_SIZE")
            if sys.platform != "darwin"
            else int(output("sysctl", "-n", "hw.memsize")),
            rust=output("rustc", "-V"),
            clang=output("clang", "--version").splitlines()[0],
            rustflags=os.environ["RUSTFLAGS"],
            clangflags=os.environ["BONDYAS_CFLAGS"],
            python=platform.python_version(),
            numpy=np.__version__,
            scipy=scipy.__version__,
            other_executables_on_path=[
                p
                for p in ("Rscript", "stata", "stata-mp", "stata-se")
                if shutil.which(p)
            ],
            input_buffer_sha256=book_hash,
            cli_max_abs=errors,
            history_max_abs=history,
            workload="GSW previous observed par coupon vs next yield at same tenor, semiannual, per 100. Independent direct PV targets for YTM. Six persistent workers for Rust and Clang and both one and six for Python. One warmup then nine in-process batches. Mean checksum via math.fsum.",
            results=records,
        )
        rendered = tables(data)
        print(rendered)
        readme = Path("README.md")
        before, start, tail = readme.read_text().partition("<!-- measurement:start -->")
        _, end, after = tail.partition("<!-- measurement:end -->")
        if start and end:
            readme.write_text(before + start + "\n\n" + rendered + "\n\n" + end + after)
        RECEIPT.write_text(json.dumps(data, indent=2, allow_nan=False) + "\n")
    else:
        data = json.loads(RECEIPT.read_text())
        assert all(data[k] == v for k, v in current.items())
        assert tables(data) in Path("README.md").read_text()
        for kernel, engines in records.items():
            for name, row in engines.items():
                assert abs(data["results"][kernel][name]["mean"] - row["mean"]) <= LIMIT


if __name__ == "__main__":
    main()
