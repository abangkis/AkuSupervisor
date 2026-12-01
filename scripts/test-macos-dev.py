"""Native integration test for the macOS development watcher and AkuSidecar."""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import tempfile
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]


def wait_for(probe, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = probe()
        if result:
            return result
        time.sleep(0.1)
    raise AssertionError(f"timed out waiting for {probe}")


def ports():
    with socket.socket() as a, socket.socket() as b:
        a.bind(("127.0.0.1", 0))
        b.bind(("127.0.0.1", 0))
        return a.getsockname()[1], b.getsockname()[1]


def kernel_tree(root):
    output = subprocess.check_output(["/bin/ps", "-axo", "pid=,ppid=,pgid="], text=True)
    rows = [list(map(int, row.split())) for row in output.splitlines()]
    tree = {root}
    while True:
        updated = tree | {pid for pid, parent, _ in rows if parent in tree}
        if updated == tree:
            break
        tree = updated
    assert tree == {pid for pid, _, group in rows if group == root}, tree
    return tree


def gone(pids):
    for pid in pids:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            continue
        return False
    return True


def exercise(directory, configured_provider):
    checkout = directory / "checkout with spaces"
    checkout.mkdir()
    for name in ["src", "dashboard", "scripts"]:
        shutil.copytree(ROOT / name, checkout / name)
    for name in ["Cargo.toml", "Cargo.lock", "build.rs"]:
        shutil.copyfile(ROOT / name, checkout / name)

    for sibling in ("AkuSidecar", "AkuBrowser"):
        (directory / sibling).symlink_to(ROOT.parent / sibling, target_is_directory=True)
    prepare_env = os.environ.copy()
    prepare_env.pop("AKU_SUPERVISOR_CONFIG", None)
    subprocess.run([checkout / "scripts/dev.sh", "--prepare"], check=True, env=prepare_env)
    config = directory / "services.json"
    data = json.loads((checkout / "config/macos/local-dev-services.json").read_text())
    control_port, service_port = ports()
    data["control"]["port"] = control_port
    service = data["services"]["akusidecar"]
    service["ports"] = [service_port]
    service["health"]["url"] = f"http://127.0.0.1:{service_port}/api/health"
    args = service["args"]
    args[args.index("--port") + 1] = str(service_port)
    args[args.index("--database") + 1] = str(directory / "sidecar.db")
    if not configured_provider:
        args.extend(["--provider", "deterministic"])
    data["services"]["treefixture"] = {
        "label": "Worker fixture", "command": "/bin/sh", "cwd": str(directory),
        "args": ["-c", "/bin/sleep 240 & wait"], "environment": {}, "ports": [],
        "health": {"type": "process"}, "restartPolicy": "manual", "shutdownGraceMs": 1000}
    config.write_text(json.dumps(data))
    logfile = directory / "watcher.log"
    with logfile.open("w") as stream:
        watcher = subprocess.Popen([checkout / "scripts/dev.sh", "--config", config, "akusidecar"],
                                   stdout=stream, stderr=subprocess.STDOUT, start_new_session=True)

    def log_contains(message, count=1, timeout=60):
        def probe():
            if watcher.poll() is not None:
                raise AssertionError(f"watcher exited ({watcher.returncode})")
            return logfile.read_text().count(message) >= count
        wait_for(probe, timeout)

    def cli(*args):
        proc = subprocess.run([checkout / "target/debug/aku-supervisor", *args, "--json",
                               "--config", config], capture_output=True, text=True, timeout=60)
        assert proc.returncode == 0, proc.stderr
        return json.loads(proc.stdout)["response"]

    def status(name):
        return next(s for s in cli("status")["services"] if s["id"] == name)

    def tracked(name):
        state = status(name)
        assert state["lifecycle"] == "running", state
        observed = kernel_tree(state["rootPid"])
        assert set(state["ownedPids"]) == observed, (state, observed)
        return observed

    def health():
        with urllib.request.urlopen(service["health"]["url"], timeout=3) as response:
            result = json.load(response)
        assert result["status"] == "ok" and result["database"]["status"] == "healthy"
        return result["instanceEpoch"]

    try:
        log_contains("Watching Rust", timeout=240)
        first = tracked("akusidecar")
        epoch = health()
        cli("restart", "akusidecar", "--reason", "macOS lifecycle verification")
        assert health() != epoch, "restart did not replace the Sidecar instance"
        if not gone(first):
            detail = subprocess.run(["/bin/ps", "-o", "pid=,ppid=,pgid=,stat=,comm=", "-p",
                                     ",".join(map(str, first))], capture_output=True, text=True)
            raise AssertionError(f"previous Sidecar processes after restart: {detail.stdout}")
        restarted = tracked("akusidecar")
        cli("stop", "akusidecar", "--reason", "macOS lifecycle verification")
        assert status("akusidecar")["lifecycle"] == "stopped" and gone(restarted)
        cli("start", "akusidecar", "--reason", "macOS lifecycle verification")
        running = tracked("akusidecar")
        cli("start", "treefixture", "--reason", "worker ownership verification")
        workers = tracked("treefixture")
        assert len(workers) == 2, workers
        original = cli("instance-status")["instance"]
        print("PASS start/status/restart/stop, native health and child ownership", flush=True)

        other = subprocess.run([checkout / "scripts/dev.sh", "--config", config],
                               capture_output=True, text=True, timeout=15)
        assert other.returncode != 0 and "Another watcher" in other.stderr, other

        source = checkout / "src/lib.rs"
        saved = source.read_bytes()
        source.write_bytes(saved + b'\ncompile_error!("deliberate fixture build failure");\n')
        log_contains("Reload skipped")
        assert cli("instance-status")["instance"]["instanceId"] == original["instanceId"]
        assert tracked("akusidecar") == running and tracked("treefixture") == workers
        source.write_bytes(saved)
        log_contains("Reload complete")
        current = cli("instance-status")["instance"]
        assert current["instanceId"] != original["instanceId"]
        assert current["executable"] == original["executable"]
        assert gone(running | workers)
        restored = tracked("akusidecar")
        health()
        print("PASS failed build preserves PIDs, successful build restores running services", flush=True)

        cli("stop", "akusidecar", "--reason", "preserve operator stop across reload")
        assert gone(restored)
        (checkout / "dashboard/app.css").touch()
        log_contains("Reload complete", 2)
        assert status("akusidecar")["lifecycle"] == "stopped"
        last = tracked("treefixture")
        watcher.send_signal(signal.SIGINT)
        assert watcher.wait(timeout=45) == 0
        assert gone(last)
        print("PASS stopped service stays stopped, Ctrl+C cleans up the owned tree", flush=True)
    except BaseException:
        print(logfile.read_text()[-12000:], flush=True)
        raise
    finally:
        if watcher.poll() is None:
            watcher.terminate()
            watcher.wait(timeout=60)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--configured-provider", action="store_true",
                        help="use the provider configured in the sibling AkuSidecar checkout")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="aku-macos-dev-") as temp:
        exercise(Path(temp), options.configured_provider)
