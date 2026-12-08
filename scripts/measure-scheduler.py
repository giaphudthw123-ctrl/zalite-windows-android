"""Compare actual scheduler sources offline; Linux timings do not certify Windows RAM/CPU."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before-ref", default="de121a7")
    parser.add_argument("--candidate-first", action="store_true")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    harness = root / "tests/scheduler-probe"
    before_ref = subprocess.check_output(
        ["git", "rev-parse", args.before_ref + "^{commit}"], cwd=root, text=True
    ).strip()
    sources = {
        "before": subprocess.check_output(["git", "show", before_ref + ":src/scheduler.rs"], cwd=root),
        "candidate": (root / "src/scheduler.rs").read_bytes(),
    }
    report = {
        "os": platform.platform(), "cpu": platform.processor(), "logical_cpus": os.cpu_count(),
        "before_ref": before_ref,
        "candidate_base": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip(),
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "dataset": "Disposable SQLite files, zero rows except one synthetic future row; no network",
        "build": "release, bundled SQLite; same compiler and dependency lock",
        "results": {},
    }
    order = ["candidate", "before"] if args.candidate_first else ["before", "candidate"]
    report["measurement"] = "Build both first, then two rounds in reversed order; fresh dataset each run"
    with tempfile.TemporaryDirectory(prefix="zalite-scheduler-") as temporary:
        binaries = {}
        target = Path(temporary) / "target"
        for name in order:
            crate = Path(temporary) / name
            (crate / "src").mkdir(parents=True)
            shutil.copy(harness / "src/main.rs", crate / "src/main.rs")
            package = "zalite-scheduler-" + name
            (crate / "Cargo.lock").write_text((harness / "Cargo.lock").read_text().replace(
                'name = "zalite-scheduler-probe"', 'name = "' + package + '"'
            ))
            manifest = (harness / "Cargo.toml").read_text().replace(
                '../../src/scheduler.rs', 'src/scheduler.rs'
            ).replace('name = "zalite-scheduler-probe"', 'name = "' + package + '"')
            manifest = manifest.replace('[lib]', '[lib]\nname = "zalite_scheduler_probe"')
            (crate / "Cargo.toml").write_text(manifest)
            (crate / "src/scheduler.rs").write_bytes(sources[name])
            source_hash = hashlib.sha256(sources[name]).hexdigest()
            env = dict(os.environ, ZALITE_SCHEDULER_SHA256=source_hash)
            subprocess.run([
                "cargo", "build", "--quiet", "--release", "--offline", "--locked",
                "--target-dir", str(target), "--manifest-path", str(crate / "Cargo.toml"),
            ], env=env, check=True)
            binaries[name] = target / "release" / (package + (".exe" if os.name == "nt" else ""))
            report["results"][name] = {
                "source_sha256": source_hash, "samples": [],
            }
        for round_number, run_order in enumerate([order, list(reversed(order))], 1):
            for index, name in enumerate(run_order):
                output = subprocess.check_output([
                    str(binaries[name]), str(Path(temporary) / f"fixture-{round_number}-{name}")
                ], text=True)
                samples = [json.loads(line) for line in output.splitlines()]
                for sample in samples:
                    if sample["source_sha256"] != report["results"][name]["source_sha256"]:
                        raise RuntimeError("Benchmark binary did not match the requested source")
                    sample.update(round=round_number, order_index=index)
                report["results"][name]["samples"].extend(samples)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
