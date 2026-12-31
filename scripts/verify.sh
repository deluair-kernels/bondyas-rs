#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
export RUSTFLAGS="-C target-cpu=native"
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
if [[ -d .github/workflows ]] && [[ -n "$(find .github/workflows -type f -print -quit)" ]]; then
    echo "CI must remain local" >&2
    exit 1
fi
if grep -REn '\.(unwrap|expect)\(' crates/bondyas-core/src; then exit 1; fi
if git ls-files | grep -E '(^|/)(\.(events\.jsonl|last\.md|prompt\.txt|runner\.sh|status)|__pycache__|target)(/|$)|\.(DONE|log|dta)$'; then
    echo "tracked runner or build files" >&2
    exit 1
fi
git diff --check
git diff --cached --check
cargo fmt --all --check
cargo clippy --locked --offline --workspace --all-targets -- -D warnings
cargo build --locked --offline --release --workspace --bins --examples
cargo test --locked --offline --release --workspace
case "$(uname -m)" in
    arm64|aarch64) cpu=-mcpu=native ;;
    *) cpu=-march=native ;;
esac
flags=(-std=c11 -Wall -Wextra -Werror -O3 "$cpu" -ffp-contract=off -pthread)
export BONDYAS_CFLAGS="${flags[*]}"
clang "${flags[@]}" benchmarks/price.c -lm -o target/price-c
if python3 -c 'import numpy, scipy' 2>/dev/null; then
    python3 benchmarks/check.py "$@"
else
    uv run --no-project --with numpy==2.6.0 --with scipy==1.18.1 python benchmarks/check.py "$@"
fi
python3 - <<'PYTHON'
from pathlib import Path
import re

pattern = re.compile(
    rb"/(?:Users|home|private/tmp|tmp/swarm)/|gh[pousr]_[a-zA-Z0-9]{30,}|"
    rb"github_pat_[a-zA-Z0-9_]{40,}|AKIA[A-Z0-9]{16}|BEGIN [A-Z ]*PRIVATE KEY"
)
for root in map(Path, ("crates", "benchmarks", "scripts", "docs", "README.md",
                       "LICENSE", "Cargo.toml", "Cargo.lock", ".gitignore")):
    for path in root.rglob("*") if root.is_dir() else [root]:
        if path.is_file() and pattern.search(path.read_bytes()):
            raise SystemExit(f"Possible credential or local path in {path}")
PYTHON
