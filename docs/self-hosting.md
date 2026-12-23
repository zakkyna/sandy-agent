# Running Sandy on your own server

**Proposed capability · 23 December 2026**

The [product specification](../SANDY-AGENT.md#where-sandy-runs) requires an optional 24/7 mode. This is a design for a future build. No server package, hosting service or uptime commitment exists today.

A bakery owner asks for a checked menu at 07:00. The approved list, PDF tool and AI are available on the owner's server. The laptop and phone can both be off overnight. The owner opens the completed PDF from the phone in the morning. A second request for yesterday's sales waits for the laptop that holds the sales file. Sandy explains that dependency without interrupting the menu job.

## Choosing a home for the workspace

- **On this computer** remains the default. The desktop starts in General, runs the included model offline and requires no server, account or hosting decision. Scheduled work depends on that computer being awake.
- **On my own server** runs the same agent without a desktop session. Target a supported Linux VPS, home server or always-on mini PC. Evaluate a NAS only if its Linux environment, persistent storage, architecture and resources pass the same checks. The phone and desktop are clients. Both may disconnect after the server accepts work.
- **Managed hosting** could follow a successful self-hosting trial. Keep this option out of setup until a service, operator, handling of private data, pricing and support obligations have been approved.

One workspace has one active host. A fresh server begins with an empty workspace. Connecting to it copies no laptop data. A second installation never acquires an existing workspace by discovering its files. Treat a [move](#moving-an-existing-workspace) as a separate capability.

## From installation to the first result

1. **Prepare the host.** An operator chooses one supported package. Show required architecture, persistent disk space, memory, compute, network, upgrade and backup needs. Record acquisition and installation effort separately from pairing. An always-on home machine still needs power and connectivity. A VPS can incur rent, storage and traffic charges.
2. **Check readiness.** Verify private storage, a single writer, current version, clock and time zone, space for a result, service restart and a supported private connection. Show what can run without a client. Test an allowed model and document tool with fictional inputs. Distinguish unavailable AI, insufficient resources and a missing grant.
3. **Connect a client.** In the trusted setup session, issue a short-lived single-use invitation. The user opens **Settings → Run Sandy → On my own server** or scans a connection code on their phone. Support an accessible alternative to a QR scan. Compare device and server identities, then confirm the scope on the host side. Close bootstrap access after setup. Never place a reusable credential in an invitation.
4. **Try it.** Show the workspace, active host, AI route, cost limits and last contact. The owner selects a sample list and approves that copy. Produce and open a checked PDF on mobile data with the laptop off. No configuration editing or network addressing belongs in the client flow.
5. **Manage access.** A trusted owner session on the server can revoke a lost phone and recover access without another paired client. Recheck device permissions before new reads, transfers, pending commands and dispatch. Closing a window or unpairing one device leaves accepted server work running. Provide distinct controls to pause schedules, stop work and shut down the host.

For the first setup study, observe at least three owners per proposed package. Time provisioning separately and record every command, support request and fee. On an already provisioned, ready host, aim for each owner to pair and open the first checked sample in five minutes without help. Failure identifies which stage needs redesign. This target is unmeasured.

## Runtime and data boundaries

Run the [same Rust host](../ARCHITECTURE.md#host-lifetime), dispatch loop, storage, contracts and permission checks on each installation. The Linux host requires no display, Flutter runtime or desktop login. A paired Flutter client can disconnect without interrupting a job. Verify restart with no desktop keyring. If a service credential is unavailable, keep that route disabled and continue independent local work. Provide two packaging paths for the same version.

| Installation | Lifecycle | Durable state |
|---|---|---|
| Docker | Pin the image by digest. Use one [Docker restart policy](https://docs.docker.com/engine/containers/start-containers-automatically/). | Mount a private [persistent volume](https://docs.docker.com/engine/storage/volumes/) on local storage and verify replacement of the container. |
| Native Linux service | Run a versioned binary under a dedicated account with [systemd](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html) managing startup, restart and graceful shutdown. | Use a private application data directory independent of the installed version. |

Run without elevated privileges or broad host mounts. Never mount a container control socket. Keep SQLite, result files and the action journal on the controlling host. Use one supervisor and an exclusive workspace lock. Disallow a second dispatcher or shared live database. Keep credentials in protected host storage. Back up consistent state and referenced immutable files, with current revocations and recovery evidence protected separately. Test recovery before claiming support.

Use the paired transport selected at T10. Keep administration private. An optional relay only forwards encrypted traffic. Require no public management endpoint, inbound port forwarding or custom security protocol. State the operator's access to data, retention, backup location and any relay dependency before moving material off a device. Restrict diagnostics to identifiers, health, versions, timings and coarse errors.

## Work while everyone is away

| Condition | Behavior |
|---|---|
| All inputs available | Run the approved task with the clients closed. Persist the result, checks and receipt. Send a generic notification if enabled. |
| Laptop needed | Show **Waiting for laptop** on that step only. Offer waiting, sharing a selected version or canceling. Recheck content, permissions and freshness when the laptop returns. Never substitute an older copy silently. |
| Server unreachable | An active client marks the view stale within 60 seconds of lost contact, with the last confirmed time. On wake, treat status as unverified until refreshed. Preserve drafts locally. Reconcile pending Stop and message IDs on reconnect. |
| Model unavailable or limit reached | Name the missing capability or exhausted allowance. Pause the dependent step. Keep access to previous results. No transfer to a paid or remote service by default. |
| Approval required | Hold the exact action for an authorized, verified user. If nobody responds before expiry, perform no action. Request a new preview if still needed. All delivery tests through M5 use a simulator. |
| Restart, full disk or unknown effect | Stop unsafe dispatch, recover durable receipts and display the last verified state. Never infer success from a timeout. Reconcile uncertain actions before offering a retry. |

A server needs its own eligible AI route. Check an on-host model against the actual hardware or use an explicitly authorized service through a supported sign-in. A laptop sign-in provides no server credential. Do not transfer cookies or provider sessions. “Only on this computer” excludes a VPS. Consent to transfer an attachment through the [composer](chat-composer.md#attach-any-file-type) grants no permission to forward it to either AI.

Before enabling a routine, show the named time zone, next occurrence, missed-run policy, source locations, output, permitted actions and finite limits per run and time window. For example, prepare one menu per local day and allow one retry within the same reservation, with zero additional spending. Include reviews, parallel branches and retries in the same allowance. Persist usage across restart and any verified move. If usage is uncertain, hold the reservation.

Use a stable routine and scheduled-slot identity. A daily draft may catch up once with current data. Skip an expired reminder. Ask before producing a backlog of period-specific reports. Define behavior for skipped or repeated local times. No burst of work after downtime. A pause or revocation wins over a missed slot. An active client cannot take over automatically on connection loss.

## Moving an existing workspace

A local process lock protects only one installation. A previous server image or a restored laptop could otherwise run the same schedule again. Keep moves disabled unless the participating hosts and execution paths can enforce a single current owner even after restoring either machine. Fresh server installation and ordinary offline desktop use have no dependency on a transfer service.

1. Preview the old and new hosts, selected records and copies, excluded files, downtime, required new grants and remaining device dependencies. Include the minimum evidence needed for receipts, versions, deletion, cost limits and pending actions. Refuse an incomplete move. Never export keys, sessions or reusable approvals.
2. Obtain explicit confirmation. Stop new dispatch, drain or hold work, record unresolved effects and take a consistent snapshot. Verify the manifest at the destination with execution disabled. Canceling before the ownership change can return the original host to service after checking authority.
3. Commit ownership once through an independently trusted record outside both restorable snapshots. Advance the ownership generation. A participating host must prove current ownership before work, scheduling and effects. Reject old generations at execution boundaries. An offline former host, old client or restored image cannot resume from a cached grant. A host version that cannot enforce this rule is ineligible to move.
4. After commit, recover only the new host, re-pair devices, review required access and reconcile pending work. Returning to the previous machine requires another verified move. If current ownership cannot be verified, keep dispatch paused. Inform owners that transfer may introduce an online verification dependency before consent.

Test crashes before and after each step in both directions, including booting the original image while the new host is unreachable. Keep the transfer mechanism an open engineering decision until U30 passes. A raw backup restore on another machine cannot bypass this rule.

## Evidence for a supported configuration

Use [U26–U30](superpowers/plans/2026-12-23-sandy-agent.md#coverage-index). For each advertised package and host class, record installation, resource use, costs, a continuous 24-hour trial including unattended scheduled work, and a separate outage, upgrade, backup and restore exercise. Record actual timestamps, power loss, missed slots, duplicate counts, revocation and pending effects. Repeat mobile control on each claimed platform. Publish only observed limits. A day of operation cannot establish an uptime guarantee.

A failed self-hosting test withholds that configuration. A failed move withholds transfer. A shared defect in permissions, data integrity or duplicate execution also blocks affected desktop paths. The original free desktop and phone pilot retains its own acceptance criteria.
