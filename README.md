# AkuSupervisor

AkuSupervisor is a generic, configuration-driven supervisor for local development services.

The current AkuSupervisor development line is `0.8.0`. The immutable `v0.7.3`
tag remains the preceding contract-aware MCP-host checkpoint. AkuSupervisor
remains development tooling and is not part of an AkuBrowser end-user bundle.

Roadmap Gates 0 through 4 are complete, making this the first usable
AkuWorkspace MVP. The visible foreground supervisor provides validated
configuration, status, start, stop, restart, operator holds, exit cleanup,
authenticated local control, durable lifecycle events, bounded service logs,
and idempotent mutations. AkuSidecar has passed live start, reasoning, hard
restart, old-tree cleanup, and SQLite-preservation validation.
Gate 5 adds one authenticated cooperative action for AkuBridge self-reload and
has passed live Chrome validation without closing Chrome or its source tabs.

Rust is the implementation language, targeting `x86_64-pc-windows-msvc` for the
initial AkuWorkspace pilot. Platform-neutral application ports and separate
Windows, Linux, and macOS adapter boundaries isolate OS integration from
the lifecycle core. macOS can run registered foreground services whose
children stay in the service process group. Use a configuration with native
executable paths, then run `cargo run -- run --config /path/to/services.json`.
See the [macOS ownership boundary](docs/platform-portability.md#macos-foreground-services)
for shutdown behavior and limitations.

See [code and dashboard structure](docs/code-structure.md) for module ownership,
embedded assets, and shared MCP script helpers.

## OpenAI Build Week role

AkuSupervisor is optional development tooling rather than part of the current
AkuBrowser portable preview. During Build Week it provided visible lifecycle
ownership, health monitoring, bounded logs, authenticated and idempotent
control, complete Windows process-tree cleanup, and cooperative AkuBridge
reload. This reduced repeated manual computer interaction while preserving an
auditable boundary around agent-assisted development.

The current runtime MCP surface is intentionally read-only: Codex can inspect
registered services, recent events, and bounded logs, but MCP cannot start,
stop, restart, reload, or bootstrap services. Those mutations remain
authenticated CLI/HTTP operations. See the
[final project story](https://github.com/abangkis/AkuBrowser/blob/main/docs/openai-build-week-submission.md)
and [Build Week evidence](https://github.com/abangkis/AkuBrowser/blob/main/BUILD_WEEK.md).

## Why AkuSupervisor instead of a generic watcher

AkuSupervisor exists for a narrower problem than a general production process
manager: a local, authenticated, browser-integrated development stack can have
persisted work in flight, multi-process Windows trees, and cooperative actions
that must complete without taking over the user's screen. Merely observing that
a launcher PID is alive is not enough.

The first post-onboarding AkuBrowser update made this boundary concrete. A
Node file watcher restarted AkuSidecar while Codex SDK reasoning was in flight.
The HTTP interruption was brief, but the persisted session was left waiting for
recovery. AkuSupervisor replaced the complete old tree, preserved SQLite, and
made the recovery auditable; after the Sidecar watcher was removed, the same
session resumed and completed X plus LinkedIn without a replacement run.

| Approach | Strongest fit | Missing boundary for AkuWorkspace |
|---|---|---|
| `node --watch`, nodemon, or an npm watcher | Fast restart of a disposable development process after source changes | A restart can interrupt a persisted job at an arbitrary stage. It normally has no health contract, complete Windows-tree ownership, durable audit, or cooperative browser action |
| PM2 or another application process manager | Mature daemon restart, log, clustering, and Node-oriented production operations | It does not by itself define cooperative extension reload acceptance, source-aware health, SQLite-preserving development handoff, or the project's authenticated local control and MCP inspection boundary |
| Docker/Compose restart and health policies | Reproducible isolation, deployable images, and service-level restart | The signed-in host Chrome profile and unpacked extension live outside the container. Container restart does not coordinate that browser state, and container isolation is heavier than the current local pilot requires |
| `systemd`, Windows Service/NSSM, `supervisord`, or an IDE task runner | OS service startup or convenient local task launch | Generic lifecycle ownership does not provide AkuWorkspace's staged development handoff, bounded old-tree cleanup, cooperative extension reload, or one canonical cross-service audit trail |
| AkuSupervisor | Visible local ownership of AkuSidecar and AkuBridge development operations | It is intentionally not a container platform, cluster scheduler, or remote production orchestrator; only the Windows platform adapter is implemented today |

AkuSupervisor's differentiators are therefore the combination of:

- configuration validation before process mutation;
- ownership and cleanup of the complete launcher/child process tree;
- bounded graceful stop/restart with operator holds and a small recovery policy;
- HTTP JSON health that distinguishes transport readiness from process presence;
- stable dependency-aware startup for explicitly related managed services;
- bounded loopback startup prerequisites checked before process creation;
- durable lifecycle events and bounded stdout/stderr access;
- an authenticated local control API with stateless read-only MCP inspection;
- cooperative Chrome extension self-reload with profile-owned target identity,
  requested, delivered, accepted, heartbeat, and completion evidence; and
- a development handoff that builds a staged Supervisor, keeps the old instance
  available until the build succeeds, restores previously running services,
  and keeps stable promotion as a separate explicit release action.

The AkuSupervisor development watcher is not the same as placing a managed
service under an in-process file watcher. It rebuilds AkuSupervisor itself into
a staging target and performs a bounded service-aware handoff. The current Go
AkuSidecar has no component watcher, Node process, or Vite development server;
its embedded UI and backend are rebuilt together, then restarted explicitly
through AkuSupervisor.

The handoff intentionally replaces the Sidecar process. The current Go
AkuSidecar preserves the application-level safety pattern introduced by the
earlier Sidecar: it publishes a new `instanceEpoch` on every start, allowing its
browser client to discard stale in-memory Bridge readiness and re-handshake
without asking AkuSupervisor to understand Chrome. This is application-level
recovery layered on top of Supervisor lifecycle ownership; it is separate from
the generic `dependsOn` lifecycle ordering between managed services.

Audit identity distinguishes these paths without changing cleanup:

- Ctrl+C, interactive `quit`, or stopping the watcher is `user/cli`; and
- a successful development-build handoff is
  `recovery/supervisor`.

Both still use the same bounded graceful stop and complete owned-tree cleanup.
There is no detach-on-exit mode; closing the foreground owner means stopping
the services it owns.

Use the simpler tool when its boundary is sufficient. AkuSupervisor is justified
when local browser state, persisted jobs, full-tree cleanup, and cooperative
cross-component evidence must be treated as one lifecycle contract.

## Before registering or updating an application

AkuSupervisor is optional lifecycle tooling. Applications remain independently
runnable and own their behavioral configuration. Register a stable launch contract
during onboarding; ordinary feature, provider/model or authentication-profile
changes should use the application's configuration, without changing registration.

Before preparing a registration draft, read
[application configuration ownership](docs/configuration-guide.md#application-configuration-ownership)
and the application's own configuration documentation. A restart can reuse the
existing registration. Registration updates are for concrete launch/topology changes,
not a replacement for an application's missing settings mechanism.

## Structure

```text
AkuSupervisor/
  docs/
    generic-local-development-supervisor-spec.md
    geofu-daily-workflows.md
    geolibre-portability.md
    geofu-plugin-portability.md
    implementation-roadmap.md
    mcp-integration-notes.md
    service-registration.md
    platform-portability.md
    testing-guide.md
  config/
    examples/
      development-workspace.services.json
      immutable-windows.services.json
  examples/
    phase2_process_tree_demo.rs
  scripts/
    test-phase2.ps1
    validate-release-version.ps1
  schemas/
    service-config.schema.json
  src/
    adapters/
    application/
    domain/
    platform/
      windows/
      linux/
      macos/
    cli.rs
    lib.rs
    main.rs
  tests/
    cli_smoke.rs
  Cargo.toml
```

## Development

```powershell
cargo run -- --help
cargo run
cargo run -- --config C:\path\to\services.json
cargo run -- status
cargo run -- instance-status --json
cargo run -- registry-status
cargo run -- events --limit 20
cargo run -- logs akusidecar --stream stdout --tail 100
cargo run -- live-logs akusidecar
cargo run -- live-logs akusidecar --stream stderr --tail 20
cargo run -- live-logs akusidecar --timezone utc
cargo run -- supervisor shutdown --reason "operator requested shutdown" --request-id "supervisor-shutdown-001"
cargo run -- restart akusidecar --actor codex --reason "source changed"
cargo run -- extension reload --actor codex --reason "load updated unpacked extension" --request-id "extension-reload-001"
cargo run -- extension status --request-id "extension-reload-001" --json
cargo run -- extension validate --actor codex --request-id "extension-release-001"
cargo run -- registration capabilities
cargo run -- registration-mcp
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

For configuration fields and copyable examples—including programs whose
codebase cannot be changed—see the
[configuration guide](docs/configuration-guide.md). Source integration is not
mandatory: an uncooperative program is stopped through the bounded owned-tree
fallback and reports `forced: true`.

Run the complete verification suite through the convenience script:

```powershell
.\scripts\test-phase2.ps1
```

### macOS development watcher

From the AkuSupervisor checkout in AkuWorkspace, run:

```sh
./scripts/dev.sh akusidecar
```

The watcher uses Python 3.9+, Cargo and the macOS host Go toolchain. It reads
the development extension ID from the sibling AkuBrowser checkout and builds
the sibling AkuSidecar command. On first launch it creates
`config/macos/local-dev-services.json` with absolute workspace paths. The
default control port is 11121 and the Sidecar health URL is
`http://127.0.0.1:11122/api/health`. Sidecar uses its configured reasoning
provider and a development database at `config/macos/.runtime/akusidecar.db`.

Use `./scripts/dev.sh --prepare` to prepare the profile and Sidecar executable
before starting them. Subsequent launches preserve local profile edits.
`./scripts/dev.sh` starts the Supervisor alone. To use an existing profile,
pass `--config /path/to/services.json` or set `AKU_SUPERVISOR_CONFIG`.

In a second terminal, use the ordinary control CLI:

```sh
./target/debug/aku-supervisor simple-status --pids --config config/macos/local-dev-services.json
./target/debug/aku-supervisor restart akusidecar --config config/macos/local-dev-services.json
```

The watcher rebuilds on Rust, dashboard or revision changes. It validates the
candidate before requesting graceful shutdown. A successful handoff restores
services observed running immediately before the handoff. Ctrl+C requests
normal cleanup. Run `python3 scripts/test-macos-dev.py` to exercise lifecycle
and reload with a disposable database, loopback ports and checkout. It uses
the deterministic provider by default. Pass `--configured-provider` to test
the provider from AkuSidecar’s own configuration.

### Windows development watcher

For live AkuSupervisor development, stop any normally running instance with
`quit` or the authenticated `supervisor shutdown` command, then start the safe
watcher:

```powershell
.\scripts\dev.ps1
```

The watcher holds a lifetime lease, so another watcher or stable process cannot
steal ownership during a development rebuild. `instance-status --json`
identifies the active PID, executable, mode, watcher PID, and instance ID when
diagnosing a port conflict.

The default starts only AkuSupervisor. To start one or more configured services
as soon as the development Supervisor is ready, pass their service IDs as
positional arguments.

For the current AkuWorkspace profile, `dev.ps1` is also the canonical entrypoint:

```powershell
.\scripts\dev.ps1 akusidecar
```

For interactive AkuBrowser development, this workspace bootstrap uses the
installed Google Chrome Stable executable with a dedicated persistent profile
at `AkuSidecar\runtime\dev-chrome-profile`. It never launches Chrome with the
user's personal `Default` profile. Chrome 137 and newer no longer honor
`--load-extension` in regular Chrome, so the first run requires one manual
step: open `chrome://extensions`, enable Developer mode, and load the workspace
`AkuBridge` directory as an unpacked extension. The dedicated profile retains
that installation and website sessions on later runs. Pinned Chrome for
Testing remains the deterministic automated-acceptance browser and is not used
for interactive Google sign-in.

Prepare that dedicated profile once with:

```powershell
.\scripts\setup-akubrowser-dev-profile.ps1
```

The helper opens only `chrome://extensions` in the workspace profile and prints
the exact unpacked AkuBridge directory to select. It does not inspect, attach
to, or modify a personal Chrome profile.

When only the generated service arguments need refreshing and the existing
Sidecar binary must remain untouched, use the bounded projection mode:

```powershell
.\scripts\dev-akuworkspace.ps1 akusidecar -BrowserProjectionOnly
```

When `akusidecar` is requested, `dev.ps1` asks the workspace adapter to compare
the generated, Git-ignored `AkuSidecar\runtime\dev\aku-sidecar.exe` with current
source version, commit, cleanliness, and recorded SHA-256. It rebuilds only when
that provenance is stale or missing. Force a rebuild when needed with:

```powershell
.\scripts\dev.ps1 akusidecar -Rebuild
```

The same bootstrap selects AkuBrowser's named `development` Bridge identity
from `AkuBrowser\config\bridge-identities.json` and projects its exact origin
into the active local `services.json` arguments. Startup prints the selected
channel, ID, authority, and projection path. The projected argument is generated
runtime state and must not be edited as a second source of truth. Production
identity selection is owned by AkuBrowser release tooling, not Supervisor.

`dev-akuworkspace.ps1` remains as a backwards-compatible wrapper, but operators
no longer need to choose between two normal development entrypoints.

`AkuSupervisor` is not a managed service ID: it is always the process launched
by this script. Unknown service IDs fail before the build and list the IDs
available in the selected configuration. Service arguments do not replace the
normal watcher banner or transition guidance. Each successful automatic start
prints an additional ownership message, and Ctrl+C uses the same bounded
graceful Supervisor cleanup for the service and its process tree.

The default startup validates the complete registry and fails fast if any
registered service is invalid, even when that service was not requested. This
protects normal development from silently accepting a broken registry. When an
unrelated project is intentionally unavailable, use the explicit escape plan:

```powershell
.\scripts\dev.ps1 akusidecar -PartialStart
```

Partial startup creates an ephemeral profile containing only the requested
service IDs and their transitive `dependsOn` closure. Included services still
receive full validation; a broken requested service or dependency still fails.
The source `services.json` is never changed, and the ephemeral profile is removed
during watcher cleanup. A normal fail-fast startup error prints the exact retry
command when positional service IDs were supplied.

Positional service IDs are processed sequentially in the order supplied
(duplicate IDs are ignored after their first occurrence). Before each target,
AkuSupervisor starts its transitive `dependsOn` services in stable topological
order. Requested services without an ordering relationship retain the supplied
order. The watcher waits for each startup contract before continuing, but an
individual failure is isolated: its stdout, stderr, and exit code are replayed
and later requests are still attempted.

The watcher builds into a staging target while the current supervisor remains
available. A successful build requests normal graceful cleanup, replaces only
the constant `target\dev\aku-supervisor.exe`, starts it again, and restores the
services that were running before the restart. A failed build leaves the old
supervisor and its services untouched. It never replaces the normal
`target\aku-supervisor.exe` and never force-kills a timed-out process. Visual
Studio Code users can also run the `AkuSupervisor: development watcher` task.
Startup and every successful handoff also require exclusive write access to the
development executable. A portless Supervisor instance that is still holding
the file therefore fails closed with its PID when discoverable, instead of
reaching `Copy-Item` or silently creating a second instance.
If the staged and development executables are already byte-identical, no copy is
needed and a read-only MCP proxy holding the image does not block watcher
startup. When the bytes differ, the watcher immediately reports that it is
waiting, includes the matching PID when discoverable, and still fails closed
without killing the owner.
The watcher also observes its selected configuration file; a valid config
change receives the same graceful handoff without restarting the watcher.
The watcher owns stdin; use the control CLI from a second terminal for
`simple-status`, `status`, `start`, `stop`, or `restart` while it is active.
It prefers the complete project-local Rust toolchain over any rustup shim found
on `PATH`, and prints the selected Cargo and Rust compiler paths before build.
At startup and after each successful rebuild it also prints `Stable status` as
`CURRENT`, `OUTDATED`, or `MISSING`, followed by the exact transition commands.
See the [testing guide](docs/testing-guide.md#7-development-watcher).

To align the Codex MCP host with the exact existing development binary, run
this standalone maintenance mode, including from a second terminal while the
watcher is active:

```powershell
.\scripts\dev.ps1 -SyncBinary
```

It selects `target\mcp\sha256-<development-binary-hash>\aku-supervisor-mcp.exe`
even when the installed host already has a matching MCP contract. The command
is read-only: it prints the current/proposed MCP configuration and the existing
installer's exact approval command. Review and run that command to stage the
binary and update both Codex MCP entries, then restart Codex to activate the
selected host. If the selected binary and configuration are already current,
it reports `CURRENT` without another apply. This mode does not build or promote
the core, start a watcher, or control services. It requires an existing
development binary and cannot be combined with startup service IDs, `-Config`,
`-Rebuild`, `-PartialStart`, or `-ReleaseCheck`.

Promoting the constant development binary to the normal stable path is a
separate, fail-closed release action:

```powershell
.\scripts\promote-stable.ps1
```

Run promotion at a release checkpoint, after the current development build has
passed its core tests and you want future normal launches to use it. Do not run
it after every watcher rebuild or while a feature is still being implemented.

Running without the watcher does not always require another promotion. If the
watcher reports `Stable status: CURRENT`, stop it with Ctrl+C and run
`.\target\aku-supervisor.exe`. If it reports `OUTDATED` or `MISSING` and the
latest development build should become normal, use this order:

1. run `.\scripts\promote-stable.ps1` from a second terminal;
2. return to the watcher and press Ctrl+C for graceful cleanup; and
3. run `.\target\aku-supervisor.exe`.

Core promotion has no AkuSidecar, AkuBrowser, or AkuBridge dependency. It runs
a bounded version preflight, skips byte-identical builds, rejects a locked
stable Windows image, copies the candidate, and verifies the promoted SHA-256.
If a normal Supervisor is using `target\aku-supervisor.exe`, recycle only that
stable-path process and retry. Long-lived Codex MCP processes must use the
separately staged content-addressed host at
`target\mcp\sha256-<binary-hash>\aku-supervisor-mcp.exe`, so ordinary core
promotion never depends on restarting Codex or overwriting an active executable.

`Cargo.toml` is the single semantic-version source. Human-facing binary
identity also includes the source revision, for example
`aku-supervisor 0.8.0 (5ac9ddc)`; a development build from uncommitted source is
marked with `-dirty`. Local stable promotion deliberately does not edit the
version or create a Git tag. Before publishing a release tag, validate the
clean candidate through the same development entrypoint:

```powershell
.\scripts\dev.ps1 -ReleaseCheck
```

The gate rejects disagreement among Cargo metadata, `Cargo.lock`, the binary,
Git HEAD, and the intended or existing `vX.Y.Z` tag. It never creates the tag.
Use `-ReleaseTag v0.8.0` only to check an explicitly supplied tag. The facade
does not start the watcher or any service in this mode; it delegates to the
separately testable `validate-release-version.ps1` implementation.

The AkuWorkspace-specific cooperative reload gate is deliberately separate:

```powershell
.\scripts\validate-akuworkspace-integration.ps1
```

Run it explicitly when a change affects AkuSidecar/AkuBridge integration. It
requires the supervised Sidecar and the existing AkuBrowser relay page, checks
all six audit stages and heartbeat identity, and never copies or promotes an
executable. This adapter-level gate is retained for evaluation and can later be
removed without weakening the generic core promotion contract.

For a visible process-tree and Ctrl+C cleanup demo, follow the
[testing guide](docs/testing-guide.md).

While `run` is active, use `status`, `start <service> [reason]`,
`stop <service> [reason]`, `restart <service> [reason]`, and `quit` in the same
terminal. The remote lifecycle client also accepts multiple service IDs in one
command (`start|stop|restart <service...>`). Requests are sent one target at a
time so the existing authenticated control API remains single-target and
auditable: start/restart honor dependencies among the requested services, stop
uses dependent-before-dependency order, and unrelated IDs retain caller order.
Explicit stop remains non-cascading. Human output labels each operation as a
batch item; `--json` returns one JSON array containing the per-service response
envelopes. If `--request-id` is supplied for a batch, deterministic `-1`, `-2`,
and so on suffixes identify the individual operations.

From a second terminal, use the control client while the foreground supervisor
continues running visibly:

```powershell
cargo run -- status
cargo run -- simple-status
cargo run -- start akusidecar
cargo run -- restart akusidecar --actor codex --reason "backend source changed"
cargo run -- events --after 0 --limit 20
cargo run -- logs akusidecar --stream stderr --tail 100
cargo run -- stop akusidecar --reason "manual development stop"
```

When `control.mcp.enabled` is `true`, the same running Supervisor exposes an
authenticated, stateless, read-only MCP endpoint at
`http://127.0.0.1:<control-port>/mcp`. It advertises exactly four tools:

```text
supervisor_list_services
supervisor_get_service
supervisor_get_recent_events
supervisor_read_logs
```

MCP cannot start, stop, restart, reload, or bootstrap anything. It uses the
existing runtime bearer token, rejects tokens in URLs, rejects any `Origin`
not explicitly listed in `control.mcp.allowedOrigins`, and caps tool results.
Native MCP clients normally omit `Origin`; an empty allow-list therefore keeps
browser-originated requests closed. Validate the active endpoint without
printing the token:

```powershell
.\scripts\test-mcp.ps1
```

Disabling or removing `control.mcp` removes `/mcp` while leaving CLI, HTTP,
service ownership, health monitoring, and cleanup unchanged. See
[MCP integration notes](docs/mcp-integration-notes.md).

Codex can use the protected runtime token without copying it into Codex config
through the stdio compatibility proxy. Bootstrap both MCP identities from the
AkuSupervisor repository with:

```powershell
.\scripts\install-codex-mcp.ps1
```

The default invocation is **plan-only**: it writes nothing, prints only the two
AkuSupervisor target sections (not unrelated configuration that may contain
secrets), and returns an exact approval command. The approval code is bound to
the current and proposed config hashes, source executable hash, config path,
and dedicated host path. Review the proposal, then run that exact command. A
stale approval fails closed. Apply preserves all unrelated TOML entries, stages
and hash-verifies the dedicated host, and atomically replaces the config. It
tells you whether a Codex restart is actually required.

By default the script targets the parent AkuWorkspace `.codex\config.toml` and
the current stable build. Use `-CodexConfigPath <path>` for another workspace,
or `-Source development` only when intentionally validating MCP behavior that
has not been promoted yet. MCP cannot bootstrap its own initial registration:
this explicit host-level approval is the one-time trust boundary. Once present,
the workspace config is available to every Codex task/agent opened in that
workspace; it is not configured separately per agent.

The resulting target sections are:

```toml
[mcp_servers.aku_supervisor]
command = "C:\\WorkspaceCodex\\AkuWorkspace\\AkuSupervisor\\target\\mcp\\aku-supervisor-mcp.exe"
args = ["mcp-proxy"]
enabled_tools = [
  "supervisor_list_services",
  "supervisor_get_service",
  "supervisor_get_recent_events",
  "supervisor_read_logs",
]
```

The proxy reads newline-delimited MCP from stdin, reads the existing ACL-
protected token file, and forwards only to the already-running `/mcp` endpoint.
It never starts AkuSupervisor or a managed service. AkuWorkspace checks this in
`.codex/config.toml`; restart Codex or begin a new task after changing MCP
configuration. The MCP host is intentionally not overwritten by
`promote-stable.ps1`. Rerun `install-codex-mcp.ps1` when MCP behavior changes;
the installer stages changed bytes beside the active host under an immutable
`sha256-<binary-hash>` directory and then atomically updates both Codex entries.
Codex may remain open during apply; restart it afterward to select the newly
configured path. Older host directories are retained intentionally because a
long-lived agent may still be executing them. `stage-mcp-host.ps1` remains the
lower-level maintenance primitive when config registration is already known to
be correct.
Ordinary core-only changes require no MCP restaging. The development watcher
and stable promotion report the dedicated host as:

- `CURRENT`: binary and MCP contract are identical.
- `CORE_ONLY_CHANGE`: binary differs but the agent-visible MCP contract is
  identical; no restaging or Codex restart is required.
- `OUTDATED`: the advertised contract differs or the selected legacy host
  cannot report one.
- `MISSING`: the selected host file is absent.

`aku-supervisor mcp-contract --json` emits the deterministic contract document
and SHA-256 fingerprint used by this decision. It includes initialize metadata,
supported protocol versions, tool definitions and input schemas, registration
capabilities, and the complete service schema, while deliberately excluding
the package/binary version. Agent-visible behavior not represented by those
documents must increment `MCP_CONTRACT_REVISION` in
`src/adapters/mcp_contract.rs`.

Generic service onboarding uses a second MCP identity, `registration-mcp`.
It self-describes the full schema and workflow, creates revision-bound drafts,
and returns `registration approve <draft-id> --commit` for the user to run in a
real terminal after reviewing the full before/after configuration. That single
human command completes approval and mutation; the agent's idempotent MCP
commit call only retrieves or confirms the result. There is no MCP approval
tool, registration never auto-starts a service, and update/unregister require
live stopped-state evidence. A running Supervisor reconciles the
committed service topology in place: unchanged services retain their process
owners and are not restarted. See
[Human-gated service registration](docs/service-registration.md).

Registration MCP startup deliberately does not parse the Supervisor profile.
`initialize`, `tools/list`, and `supervisor_registration_get_schema` therefore
remain available when the runtime configuration is absent, malformed, or from
a newer contract. Tools that need the current revision, drafts, or mutations
open and validate the profile on demand and return a structured tool error
without terminating the MCP session. The read-only stdio proxy similarly parses
only its required `control` projection, keeping service and cooperative-action
schema evolution outside its transport boundary.

The foreground console also follows the secret-free registration audit. An MCP
prepare, interactive approval, and MCP commit appear with UTC timestamp, actor,
operation, service, draft, request ID, and proposed revision. Existing audit
history is not replayed when the Supervisor starts.

The live registry revision is independently inspectable:

```powershell
.\target\aku-supervisor.exe registry-status
.\target\aku-supervisor.exe registry-status --json
```

It reports the configuration revision active in memory, the valid revision
observed on disk, and `current`, `pending`, `deferred`, or `rejected`. A
registration commit waits for a bounded acknowledgment and returns that actual
runtime result; `offline` means no running Supervisor could be queried and the
committed file will be loaded on the next normal startup.

`simple-status` shows a compact table shared with the watcher. The `OWNED APPS`
column groups the Supervisor-owned process tree by executable name (for example,
`aku-sidecar.exe x1,codex.exe x1,node.exe x4`); names are diagnostic only and
the Job Object PID membership remains the ownership authority. Use
`simple-status --pids` when the raw PID list is useful. The detailed
`status --json` response retains `ownedPids` and also exposes best-effort
`ownedProcesses` entries with `pid` and optional `name`. If disk and runtime
diverge, `simple-status` prepends one bounded `REGISTRY WARNING` with state,
active revision, disk revision, and diagnostic detail.

### Single-page service dashboard

Start AkuSupervisor as usual, then open the control listener's loopback address
in a browser. With the default development configuration, use:

```powershell
http://127.0.0.1:11121/
```

The HTML, CSS, and JavaScript are embedded in the Rust binary and served by the
existing control HTTP listener. No Node.js runtime, npm packages, separate
dashboard process, or additional Cargo dependency is required. The page reads `/v1/services` and `/v1/health`
directly. It displays lifecycle and desired state, health, root PID, owned
processes/PIDs, operator holds, and HTTP shortcuts inferred from registered
ports. All interface text is in English. Search, a running-service filter, manual refresh, and five-second
automatic refresh keep the table compact. A port-based URL is a convenience
link, not proof that a port serves a web UI; stopped services may be
unavailable. Services without declared ports have no URL. Failed refreshes
retain the previous snapshot and show an error.

Each service has a Start/Stop control based on its observed lifecycle and process
ownership. Transitional, unknown, stale, and pending states disable controls.
Running services also offer Restart beside Stop. Restart is one core operation
with launch preflight before shutdown, rather than separate browser Stop and
Start requests. On the Running filter, its target remains visible while the
request and status refresh are in progress. If restarting fails and leaves the
service stopped, that row stays visible with its actual state so Start remains
reachable. It returns to ordinary filtering once a fresh snapshot shows Running.
Failed or unhealthy services with owned processes offer Stop before another
Start. Controls follow the same application policy, launch validation, ownership
safety, and audit path as CLI operations; requests are attributed to `user_ui`.
The page displays progress and errors, refreshes after commands, and never
automatically repeats a command whose outcome is unknown.

Static routes require a loopback peer and `Host`. Browser controls additionally
require the listener's exact loopback host/port, a matching `Origin`, JSON, and a
scoped dashboard token held only in page memory. The page obtains this token via
`GET /dashboard/v1/session` with `X-Dashboard-Request: 1`, then sends
`POST /dashboard/v1/services/<id>/start`, `/stop`, or `/restart` with `X-Dashboard-Token` and a
unique `requestId`. This capability changes when the Supervisor instance changes
and does not expose the primary bearer token or authorize other control routes.
Repeated request IDs replay the original result; reuse for a different command
is rejected. No cross-origin access is enabled. Dashboard controls do not edit
registration or restart Supervisor.
Responses use a restrictive content security policy, disable caching, and
prevent MIME sniffing and referrer disclosure.

Rust regression coverage for embedded asset routing and API behavior runs with:

```powershell
cargo test --all-features
```

Browser helper regressions need only Rust and a browser. From the repository
root, compile and run the disposable mock fixture:

```powershell
New-Item -ItemType Directory -Path target -Force | Out-Null
rustc --edition=2024 tests\fixtures\dashboard_browser.rs -o target\dashboard-browser-fixture.exe
.\target\dashboard-browser-fixture.exe
```

Open the printed URL plus `tests/dashboard-browser.html` for the helper
assertions, or its root for the UI. The fixture serves synthetic services and
mock Start/Stop/Restart actions that change only fixture memory. It exits after ten
minutes and never starts Supervisor or managed services. Its
`/fixture/unavailable` and `/fixture/available` routes toggle a simulated
services API failure for checking retained snapshots and recovery. Other
`/fixture/*` controls simulate expired access, command errors, and delayed
responses. These test routes and test pages are not served by the production
control listener.

After a compatible extension build has been loaded into Chrome once, either the
user or Codex can request the only browser-side mutation exposed by
AkuSupervisor:

```powershell
.\target\aku-supervisor.exe extension reload `
  --actor codex `
  --reason "load updated AkuBridge build" `
  --request-id "bridge-reload-20260714-001"
```

The command invokes the profile-selected cooperative `reload_self` target. For
AkuWorkspace, the relay travels through the open AkuBrowser tab, stores one
short-lived originating-tab marker, invokes `chrome.runtime.reload()`, and lets
the new worker invoke `chrome.tabs.reload()` for only that local tab. It
succeeds only after Sidecar observes the expected new build heartbeat.
Delivery uses a long poll that starts only after the local page completes a
compatible AkuBridge capability handshake. An AkuBrowser URL opened in a
browser without the extension remains passive and cannot consume the action.
The eligible background AkuBrowser tab therefore does not depend on a
one-second page timer. The CLI waits by default; use `--no-wait` and later
`extension status --request-id <id>` when asynchronous control is preferable.
Transport failures are retried with bounded backoff only for reads and
idempotent requests; mutations without a request ID are never retried.
Use `--json` on any remote command for one machine-readable JSON envelope with
the configuration path, control API, and response. It does not expose arbitrary
extension commands, Chrome management, CDP, tab closure, or whole-browser restart. See the
[cooperative extension reload design](docs/chrome-extension-reload.md).

`user` is the default client actor. A user CLI mutation without `--reason`
receives a bounded reason such as `user CLI start request` at the CLI boundary;
an explicit reason remains available when more context is useful. Codex must
pass `--actor codex` and an explicit `--reason`. Every request sent to the
control protocol therefore contains a reason and can select only a service
already registered in configuration; executable paths and arguments are never
accepted by the control protocol. Audit and operation responses preserve Codex as
`{"actorType":"agent","actorId":"codex"}` while older string-valued journal
records remain readable. Use `--request-id <id>` when a caller may retry a
mutation; an identical retry replays the original response, while reusing the
ID for different input is rejected. A user stop creates a hold that blocks a later Codex
start or restart until a user explicitly starts or restarts the service.

Without `--config`, AkuSupervisor resolves configuration in this order:

1. `AKU_SUPERVISOR_CONFIG` environment variable;
2. `%LOCALAPPDATA%\AkuSupervisor\services.json` on Windows.

If the selected file does not exist, startup fails clearly and does not create
an empty configuration. On successful startup, the terminal prints the
absolute configuration path and whether it came from `--config`,
`AKU_SUPERVISOR_CONFIG`, or the default user location.

Startup also prints the loopback API address, token-file path, lifecycle
journal, and service-log directory. A 256-bit token is generated on first
startup using Windows CNG and its file receives a protected current-user-only
DACL. The token value is never printed and must not be pasted into commands;
the client reads it from the configured runtime file.

Runtime artifacts use this layout:

```text
.runtime/
  control-token
  supervisor.jsonl
  cooperative-actions.jsonl
  services/
    akusidecar.stdout.log
    akusidecar.stderr.log
```

Each output stream rotates continuously at 5 MB and retains five generations.
The `events` command returns at most 200 records per request; `logs` returns at
most 1,000 lines from the active generation.

`live-logs <service>` follows both stdout and stderr by default, beginning with
the last 50 merged lines. Use `--stream stdout` or `--stream stderr` to select
one stream, `--tail 0` to skip history, and `--json` for the native NDJSON
event contract. Ctrl+C stops only the viewer; it does not stop the managed
service or AkuSupervisor. The persistent rotating files remain authoritative.
A slow viewer receives an explicit `gap` event instead of blocking the service
log pump. The viewer remains attached across service restarts. If
AkuSupervisor itself restarts, it reconnects with a Hub-scoped composite
cursor, reports `hub_reset`, and replays the current bounded tail; restored
file lines are visibly marked `/replay`. See the
[live-log design](docs/live-logs.md).

The lifecycle journal is always complete. The optional root setting
`observability.consoleEvents` controls whether its persisted records are also
mirrored to the visible Supervisor terminal: `off`, `lifecycle` (the default),
or `verbose`. Failures remain visible on stderr even in `off` mode. The default
prints one bounded line such as:

```text
[2026-07-16 17:42:13.527 +07:00] [event #244] geofu-be start: stopped -> running (user/cli, success)
```

Persistent JSONL records and JSON/NDJSON output remain canonical UTC. Human
terminal output defaults to the machine's local timezone and always includes
its numeric offset. Use `--timezone utc` with the foreground Supervisor or
`live-logs` when UTC presentation is preferred. The development scripts expose
the same choice as `-Timezone utc`.

See the [configuration guide](docs/configuration-guide.md) for the distinction
between Supervisor lifecycle events and managed-service stdout/stderr logs.

The Windows proof for the npm/Rollup service, including the generic HTTP
chunked-transfer health fix and graceful owned-tree shutdown evidence, is in
the [Geofu plugin portability proof](docs/geofu-plugin-portability.md).
The development and production deployment boundaries across all three
Geofu-family repositories are mapped in the
[Geofu daily workflows](docs/geofu-daily-workflows.md).

The operational AkuWorkspace profile is deliberately local at:

```text
%LOCALAPPDATA%\AkuSupervisor\services.json
```

It normally registers AkuSidecar, Geofu BE, the Geofu plugin development
server, and the daily GeoLibre LAN mode, but their paths and application
versions belong to the workstation rather than this repository. Use the
human-gated registration MCP to review and update that file. Do not maintain a
second operational working copy in this repository: the active local profile
is the sole operational source of truth.

[`config/examples/development-workspace.services.json`](config/examples/development-workspace.services.json)
is the tracked, machine-independent contract fixture. It uses illustrative
paths and stable expectations; it is not an AkuWorkspace runtime profile.

Keep the local service profile's `environment` map empty for normal AkuBrowser
use.
Provider, models, efforts, timeout, sources, and bounded engine settings belong
in the strict Sidecar configuration and AkuBrowser Settings surfaces.
AkuSidecar no longer accepts legacy environment aliases.

The profile's health contract is enforced at runtime. Start and restart wait up
to `startupDeadlineMs`; afterward a one-second monitor keeps `processReady`,
`transportReady`, health status, detail, and check time current. A process that
starts successfully but misses its health contract remains Supervisor-owned and
enters `unhealthy`, distinct from `spawn_failed`. A later successful probe
returns it to `running`.

`http-json` health keeps readiness and observation separate. Its default
`pathMode` is `shallow`, preserving the top-level scalar contract. Set
`pathMode` to `json-pointer` when an existing application exposes readiness
under nested JSON paths. `expect` entries are mandatory and fail health.
Optional `observe` paths copy volatile metadata such as versions into
`health.observed`; observed values never affect lifecycle state. The current
semantic HTTP probes accept loopback `http://` endpoints; use `tcp-connect` or
expose a separate loopback HTTP health endpoint for an HTTPS-only development
server.

The same monitor reconciles unexpected process-tree exits. It releases an owner
only after the complete owned tree is empty and the launcher exit status is
available; a launcher that exits while a watcher/server descendant remains is
not treated as terminal. Snapshots expose `desiredState`, `startedAtUnixMs`,
`lastExitCode`, `lastExitAtUnixMs`, and `restartCount`.

`restartPolicy: "manual"` leaves an exited service in `failed` and permits a
later authenticated start. `restartPolicy: "on-failure"` journals the exit and
attempts at most one recovery restart after a nonzero exit. A second exit inside
the 60-second stability window stays `failed`; an explicit stop always wins a
race with recovery.

Successful stop and restart responses include a platform-neutral `shutdown`
object. It exposes `ownedPidsBefore`, `ownedPidsAfter`,
`gracefulSignalSent`, an optional `gracefulSignalError`, and `forced`. The same
object is persisted on the lifecycle journal record, so operators and MCP
clients can distinguish cooperative shutdown from the bounded forced fallback
without inferring it from elapsed time or service logs.

If Windows accepts forced cleanup but the Job Object is still draining after
the bounded confirmation interval, the action returns `termination_pending`
instead of a false final failure. AkuSupervisor keeps the owner, records the
later terminal completion, and for restart waits to spawn the replacement
until the old tree is proven empty. Failed lifecycle records include a bounded,
single-line, known-secret-redacted `errorDetail`.

## Project documents

- [Product specification](docs/generic-local-development-supervisor-spec.md)
- [Configuration guide](docs/configuration-guide.md)
- [Cooperative shutdown recipes](docs/cooperative-shutdown-recipes.md)
- [Implementation roadmap](docs/implementation-roadmap.md)
- [Testing guide](docs/testing-guide.md)
- [Platform portability boundary](docs/platform-portability.md)
- [MCP integration notes](docs/mcp-integration-notes.md)
- [Cooperative Chrome extension reload](docs/chrome-extension-reload.md)
- [Geofu BE portability proof](docs/geofu-be-portability.md)
- [Geofu plugin portability proof](docs/geofu-plugin-portability.md)
- [GeoLibre portability proof](docs/geolibre-portability.md)
- [Geofu daily development and deployment workflows](docs/geofu-daily-workflows.md)
