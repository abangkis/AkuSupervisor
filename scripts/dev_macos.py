"""macOS development watcher for AkuSupervisor."""
import argparse
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
DEV = ROOT / "target" / "dev-macos"
PROFILE = ROOT / "config" / "macos" / "local-dev-services.json"
SIDECAR = ROOT.parent / "AkuSidecar"
SIDECAR_BIN = DEV / "aku-sidecar"


def log(message):
    print(f"[watch] {message}", flush=True)


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def workspace_profile():
    """Materialize once so registration changes and local edits survive restarts."""
    if PROFILE.exists():
        return
    identities = read_json(ROOT.parent / "AkuBrowser" / "config" / "bridge-identities.json")
    extension = identities["profiles"]["development"]["extensionId"]
    if not re.fullmatch("[a-p]{32}", extension):
        raise ValueError("invalid development extension ID in bridge-identities.json")
    settings = SIDECAR / "config" / "sidecar.json"
    port = read_json(settings)["server"]["port"]
    database = PROFILE.parent / ".runtime" / "akusidecar.db"
    service = {
        "label": "AkuSidecar", "cwd": str(SIDECAR), "command": str(SIDECAR_BIN),
        "args": ["--config", str(settings), "--dev", "--database", str(database),
                 "--port", str(port), "--bridge-extension-origin", f"chrome-extension://{extension}/"],
        "environment": {}, "ports": [port], "restartPolicy": "manual", "shutdownGraceMs": 10000,
        "health": {"type": "http-json", "url": f"http://127.0.0.1:{port}/api/health",
                   "timeoutMs": 2000, "startupDeadlineMs": 30000, "expect": {"status": "ok"}},
    }
    profile = {"version": 2, "control": {"host": "127.0.0.1", "port": 11121,
               "tokenFile": ".runtime/control-token"}, "services": {"akusidecar": service}}
    PROFILE.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=PROFILE.parent, mode="w", encoding="utf-8") as tmp:
        json.dump(profile, tmp, indent=2)
        tmp.write("\n")
        tmp.flush()
        try:
            os.link(tmp.name, PROFILE)
        except FileExistsError:
            return
    log(f"Created workspace profile {PROFILE}")


def bootstrap_sidecar():
    DEV.mkdir(parents=True, exist_ok=True)
    log("Building the native AkuSidecar development binary")
    with tempfile.TemporaryDirectory(dir=DEV) as staging:
        candidate = Path(staging) / "aku-sidecar"
        subprocess.run(["go", "build", "-trimpath", "-o", candidate, "./cmd/akusidecar"],
                       cwd=SIDECAR, check=True)
        candidate.replace(SIDECAR_BIN)


def fingerprint():
    files = [ROOT / name for name in ("Cargo.toml", "Cargo.lock", "build.rs")]
    files.extend((ROOT / "src").rglob("*.rs"))
    files.extend(p for p in (ROOT / "dashboard").rglob("*") if p.suffix in (".html", ".css", ".js"))
    state = []
    for path in sorted(files):
        try:
            stat = path.stat()
        except FileNotFoundError:
            continue
        state.append((path, stat.st_ino, stat.st_size, stat.st_mtime_ns))
    revision = subprocess.run(["git", "rev-parse", "--verify", "HEAD"], cwd=ROOT,
                              capture_output=True).stdout.strip()
    return revision, state


@contextlib.contextmanager
def watcher_lease(runtime, config):
    runtime.mkdir(parents=True, exist_ok=True)
    with (runtime / "development-watcher.lock").open("a+b") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise RuntimeError(f"Another watcher owns {runtime}") from error
        identity = runtime / "development-watcher.json"
        watcher_id = uuid.uuid4().hex
        data = {"schemaVersion": 1, "watcherId": watcher_id, "watcherProcessId": os.getpid(),
                "startedAtUnixMs": int(time.time() * 1000), "repository": str(ROOT),
                "configuration": str(config)}
        tmp = identity.with_suffix(".tmp-" + watcher_id)
        tmp.write_text(json.dumps(data), encoding="utf-8")
        tmp.replace(identity)
        try:
            yield watcher_id
        finally:
            identity.unlink(missing_ok=True)


class Watcher:
    def __init__(self, config, options, watcher_id, staging):
        self.config = config
        self.options = options
        self.staging = staging
        self.binary = staging.parent / "aku-supervisor"
        self.candidate = staging / "candidate"
        self.shutdown_file = staging / "shutdown-request"
        self.env = dict(os.environ, AKU_SUPERVISOR_WATCHER_ID=watcher_id,
                        AKU_SUPERVISOR_WATCHER_PID=str(os.getpid()),
                        AKU_SUPERVISOR_DEV_SHUTDOWN_FILE=str(self.shutdown_file))
        self.child = None
        self.stopping = False

    def interrupt(self, _signum, _frame):
        self.stopping = True

    def build(self):
        log("Building AkuSupervisor")
        target = ROOT / "target"
        subprocess.run(["cargo", "build", "--locked", "--bin", "aku-supervisor", "--target-dir", target],
                       cwd=ROOT, check=True)
        shutil.copy2(target / "debug" / "aku-supervisor", self.candidate)

    def validate(self, services):
        args = [self.candidate, "validate-startup", "--json", "--config", self.config]
        for service in services:
            args.extend(["--service", service])
        check = subprocess.run(args, stdout=subprocess.PIPE, text=True)
        result = json.loads(check.stdout)
        if check.returncode or result.get("valid") is not True:
            raise ValueError(f"Startup validation failed: {result.get('error', result)}")

    def query(self, command):
        args = [self.binary, command, "--json", "--config", self.config]
        result = subprocess.run(args, capture_output=True, text=True, timeout=5)
        if result.returncode:
            raise RuntimeError(result.stderr.strip() or f"{command} failed")
        return json.loads(result.stdout)["response"]

    def verify_owner(self):
        if self.child.poll() is not None:
            raise RuntimeError(f"Supervisor exited with status {self.child.returncode}")
        owner = self.query("instance-status")["instance"]
        if (owner["processId"] != self.child.pid or owner["watcherProcessId"] != os.getpid()
                or owner["mode"] != "development_watcher"):
            raise RuntimeError("The control endpoint belongs to a different Supervisor")

    def launch(self):
        self.shutdown_file.unlink(missing_ok=True)
        self.child = subprocess.Popen([self.binary, "run", "--config", self.config,
                                      "--timezone", self.options.timezone],
                                     cwd=ROOT, env=self.env, stdin=subprocess.DEVNULL,
                                     start_new_session=True)
        deadline = time.monotonic() + 15
        while not self.stopping:
            try:
                self.verify_owner()
                log(f"Supervisor ready (PID {self.child.pid})")
                return
            except (RuntimeError, subprocess.TimeoutExpired) as error:
                if self.child.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError(f"Supervisor startup failed: {error}") from error
                time.sleep(0.1)

    def start(self, services, reason):
        for service in services:
            if self.stopping:
                break
            self.verify_owner()
            subprocess.run([self.binary, "start", service, "--actor", "user", "--reason", reason,
                            "--config", self.config], check=True)

    def shutdown(self, reason):
        if self.child is None or self.child.poll() is not None:
            return
        log(reason)
        tmp = self.shutdown_file.with_suffix(".tmp")
        tmp.write_text(reason, encoding="utf-8")
        tmp.replace(self.shutdown_file)
        try:
            result = self.child.wait(timeout=self.timeout)
        except subprocess.TimeoutExpired:
            # Preserve the lease and request file while the old instance still owns its services.
            log(f"PID {self.child.pid} is still cleaning up; waiting before releasing its lease")
            result = self.child.wait()
        if result:
            raise RuntimeError(f"Supervisor cleanup exited with status {result}")

    def reload(self):
        try:
            self.build()
            self.verify_owner()
            services = [s["id"] for s in self.query("status")["services"] if s["lifecycle"] == "running"]
            self.validate(services)
            self.verify_owner()
        except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
            log(f"Reload skipped; current Supervisor retained ({error})")
            return
        if self.stopping:
            return
        previous = self.staging / "previous"
        previous.unlink(missing_ok=True)
        os.link(self.binary, previous)
        self.shutdown("Development rebuild")
        if self.stopping:
            return
        try:
            self.candidate.replace(self.binary)
            self.launch()
        except (RuntimeError, OSError):
            log("Candidate startup failed; restoring previous binary")
            self.shutdown("Failed candidate cleanup")
            previous.replace(self.binary)
            self.launch()
        for service in services:
            try:
                self.start([service], "development watcher restored running service")
            except subprocess.CalledProcessError as error:
                log(f"Could not restore {service}: {error}")
        log("Reload complete")

    def run(self):
        for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            signal.signal(sig, self.interrupt)
        config = read_json(self.config)
        self.timeout = 30 + sum(s.get("shutdownGraceMs", 0) / 1000 for s in config["services"].values())
        state = fingerprint()
        try:
            self.build()
            self.validate(self.options.services)
            if self.stopping:
                return
            self.candidate.replace(self.binary)
            self.launch()
            self.start(self.options.services, "development watcher startup")
            log(f"Watching Rust and dashboard sources. Config: {self.config}")
            changed_at = None
            while not self.stopping:
                if self.child.poll() is not None:
                    raise RuntimeError(f"Watched Supervisor exited with status {self.child.returncode}")
                time.sleep(0.3)
                current = fingerprint()
                if current != state:
                    state, changed_at = current, time.monotonic()
                elif changed_at is not None and time.monotonic() - changed_at >= 0.6:
                    changed_at = None
                    self.reload()
        finally:
            self.shutdown("development watcher stopped by user")


def main():
    parser = argparse.ArgumentParser(prog="dev.sh", description=__doc__)
    parser.add_argument("services", nargs="*", help="service IDs to start after Supervisor is ready")
    parser.add_argument("--config", type=Path, default=os.getenv("AKU_SUPERVISOR_CONFIG"))
    parser.add_argument("--prepare", action="store_true", help="prepare the workspace profile and AkuSidecar binary, then exit")
    parser.add_argument("--timezone", choices=("local", "utc"), default="local")
    options = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("this development watcher requires macOS")
    config = options.config.expanduser().resolve() if options.config else PROFILE
    if config == PROFILE:
        workspace_profile()
        if options.prepare or "akusidecar" in options.services:
            bootstrap_sidecar()
    elif options.prepare:
        parser.error("--prepare is for the generated workspace profile")
    if options.prepare:
        log(f"Prepared {config}")
        return
    token = Path(read_json(config)["control"]["tokenFile"])
    if token.is_absolute() or ".." in token.parts or not token.name:
        raise ValueError("control.tokenFile must be relative to the configuration directory")
    runtime = config.parent / token.parent
    key = hashlib.sha256(os.fsencode(config)).hexdigest()[:16]
    directory = DEV / key
    directory.mkdir(parents=True, exist_ok=True)
    with watcher_lease(runtime, config) as watcher_id:
        with tempfile.TemporaryDirectory(dir=directory) as tmp:
            Watcher(config, options, watcher_id, Path(tmp)).run()


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(f"[watch] {error}")
