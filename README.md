# p99-logger-client

A native Rust client that logs into an EverQuest server, enters an existing
character, keeps the character at its saved position, and writes received
communications as JSONL. It runs headlessly without Wine or the EverQuest
executable.

The client supports Project 1999's Titanium protocol and Project Quarm's
Windows TAKP/EQMac protocol. Earlier builds logged live auction and OOC
messages on P99 Green, including complete item links. Quarm login, zone
entry, received chat, and outbound tells have been
exercised through the Android client. A live retest also confirmed that the DLL
version announcement removes the outdated-client warning. See
[the Quarm protocol notes](docs/quarm-protocol.md) for the packet flow and
validation limits.

## Configuration

Copy [config.example.json](config.example.json) to a private location and set
the login account, password, exact server-list name, and existing character.
Keep the configuration and output private. The included Compose setup uses
`.local/`, which Git and Docker both exclude.

`protocol` selects the client family and its default login endpoint. It may be
omitted for existing P99 configurations.

| `protocol` | Default login endpoint | Status |
| --- | --- | --- |
| `project1999` | `login.eqemulator.net:5998` | Live tested |
| `quarm` | `loginserver.takproject.net:6000` | Live login, chat, and version announcement |

The public P99 server-list names are:

| Server | `server` value |
| --- | --- |
| Green | `Project 1999: Green (Velious, PvE)` |
| Blue | `Project 1999: Blue (Velious, PvE)` |
| Red | `Project 1999: Red (Kunark, PvP)` |

The only required values are the login account, password, server, and
character. A fictional Blue configuration is:

```json
{
  "user": "EXAMPLE_LOGIN_ACCOUNT",
  "pass": "EXAMPLE_PASSWORD",
  "server": "Project 1999: Blue (Velious, PvE)",
  "character": "ExampleCharacter"
}
```

The account and character must already exist; this client does not create or
modify them. The `server` value is matched case-insensitively against the name
returned by the live server list, so retain its punctuation and spacing.

A fictional Quarm configuration is:

```json
{
  "protocol": "quarm",
  "user": "EXAMPLE_TAKP_LOGIN_ACCOUNT",
  "pass": "EXAMPLE_PASSWORD",
  "server": "The Project Quarm Server Server",
  "character": "ExampleCharacter"
}
```

The repeated `Server` in Quarm's name is intentional: the TAKP login service
appends ` Server` to the registered world name. Use the complete server-list name.

The optional fields are `protocol` (default `project1999`), `host`, `port`,
`assets`, `output`, `health`, `channels`, `include_raw` (default `false`),
[`reconnect_seconds`](#reconnecting) (default `30`), `stream`, and
[`pc_profile`](#the-pc-that-p99-sees) (default `/pc/profile.json`).
`host` and `port` override the selected protocol's endpoint. With no `output`,
JSONL is written only to standard output. Omitting `stream` disables the HTTP
listener and its spool.

For P99, omitting `assets` uses the inventory compiled into the binary; set it
to a readable path to override that inventory. Quarm's implemented handshake
does not use this inventory. The example supplies the fixed `output` and
`health` paths used by Compose, so P99 users still edit only the four required
values.

Omit `channels` to log every decoded communication category. Set it to a list
to keep only selected categories. These examples are equivalent; the short
names match the familiar EverQuest chat commands:

```json
"channels": ["auction", "ooc"]
```

```json
"channels": ["auc", "ooc"]
```

To collect only guild chat, use `"channels": ["gu"]`. The canonical names are
`guild`, `group`, `shout`, `auction`, `ooc`, `broadcast`, `tell`, `tell_echo`, `say`,
`gm_say`, `raid`, `emote`, `motd`, `system`, `guild_motd`, `guild_motd_reply`, and `unknown`.
Filtering applies to decoded chat records; malformed recognized packets remain
visible as `decode_error` records.

### P99 asset inventory

The pinned SDK bundles the P99 V64 inventory, including `spells_us.txt`,
`dsetup.dll`, and `p99_assets.s3d`. A configured `assets` file overrides it.
After upgrading, remove an outdated override or regenerate it from the patched
installation. During world login and zone handoff the server supplies a list
of filenames. The client sends only the requested checksums. No zone selection
is needed in the configuration.

To generate a custom inventory, run the following command with the current
game files. The collector only needs the resulting JSON file.

```sh
mkdir -p .local/collector/config
docker run --rm --network none --user "$(id -u):$(id -g)" \
  --mount "type=bind,source=/absolute/path/to/EverQuest,target=/eq,readonly" \
  --mount "type=bind,source=$(pwd)/.local/collector/config,target=/out" \
  ghcr.io/eq-p99-tools/p99-logger-client:latest \
  scan-assets /eq /out/assets.json
```

Then add `"assets": "/config/assets.json"` to the private configuration. The
Compose configuration already mounts that directory read-only at `/config`.

By default, `scan-assets` inventories the known validation files, all installed
`.s3d` and `.eqg` archives, and zone `_chr.txt` and `_assets.txt` lists. Account
settings, character settings, and chat logs are not scanned. Only filenames,
sizes, and CRC32 values for measured files are stored; absent files are omitted.

To scan an exact set of files instead, pass a text file containing their names
as the final `scan-assets` argument. For an unrecognized filename in a server
manifest, the client emits a warning and sends checksum `0`, letting the server
decide whether to accept it. Older inventories containing explicit `null`
entries remain supported and also send `0`. If the server requires the real
checksum, refresh the inventory; retrying alone cannot fix it. Malformed
manifests still fail validation. The expanded inventory covers installed
assets, but live zone entry has only been verified in East Commonlands.

If the server allows login with a warning about game files, the collector
writes the warning to standard error and continues. It lists any recognized
files or prints a general warning if it has no names. A later refusal still
stops the login attempt.

## Run with Compose

For a first run, create the private configuration and data directories, and the
folder that [every logger on this PC shares](#run-several-loggers-on-one-pc).

```sh
mkdir -p .local/collector/config .local/collector/data ~/.config/p99-logger-client
cp -n config.example.json .local/collector/config/config.json
chmod 600 .local/collector/config/config.json
```

Edit `.local/collector/config/config.json` before starting the collector.
Use `docker compose build` first to run the source in your checkout.

```sh
P99_UID=$(id -u) P99_GID=$(id -g) docker compose up -d
tail -f .local/collector/data/chat.jsonl
docker compose ps
docker compose logs --tail 30 collector
```

The container runs as the configured unprivileged UID/GID, drops all Linux
capabilities, uses a read-only root filesystem and configuration mount, and
appends JSONL to `.local/collector/data/chat.jsonl`. Its health check requires
completed zone entry and recent valid server traffic.

The JSONL file is append-only and needs an external retention policy.

### The PC that P99 sees

On Project 1999 the collector sends two things about the PC it runs on, as the
official client does: a weekly system-info report, and a computer and user name
at every login. Both should be valid, and the same for every logger on a PC.
Project Quarm gets neither, and a Quarm logger does not use the files below.

A container has no display or graphics card to measure, so the hardware comes
from a **PC profile**, a JSON file at `pc_profile`. The first logger to start
creates it with a common desktop PC, a display that suits it, a window size, a
Windows version and a user name, each chosen at random and the common ones more
often. After that the program never changes it, and neither does an update. This
is a made-up example:

```json
{
  "user_name": "sample",
  "windows": "xp_sp2",
  "cpu": "Example(R) CPU 1000 @ 3.00GHz",
  "graphics_card": "Example Graphics 100",
  "desktop": [1920, 1080],
  "window": [800, 600],
  "refresh_hz": 60
}
```

| Field | Allowed values |
| --- | --- |
| `user_name` | 1 to 15 characters |
| `windows` | `xp_sp2`, `xp_sp3` or `win10_11` |
| `cpu` | 1 to 50 characters |
| `graphics_card` | 1 to 32 characters, or up to 64 with `win10_11` |
| `desktop` | width and height, at least 1280 by 1024 |
| `window` | width and height, at least 640 by 480 and no larger than `desktop` |
| `refresh_hz` | 1 to 1000 |

Text must be printable ASCII. Every field is required and no others are allowed.
If the file exists but can't be used, the collector names the field and stops
before login. It leaves the file as it is.

To change the profile, stop every logger on the PC, edit the file and start them
again, since they read it only at start. To use it on another PC, copy it into
that PC's shared folder before the first logger starts there.

The computer name is the PC's own. Compose mounts the host's `/etc/hostname` at
`/pc-hostname`, and the collector sends it the way Windows writes such names:
the part before the first dot, in capitals, with only letters, digits and
hyphens, up to 15 characters. Without that mount it sends the container's name,
which is an ID that changes whenever the container is recreated. On Docker
Desktop the mounted name is the one of Docker's virtual machine, not the PC's.
If the host has no `/etc/hostname`, Docker creates an empty folder there for the
mount; leave that mount out on such a host.

If the shared folder isn't mounted or can't be written, the collector still
runs. It logs which folder to mount, takes the user name from `USER`, and
reports a built-in Windows XP Service Pack 2 PC with an 800x600 screen.

The time of the last weekly report is kept in a `sysinfo` file beside the health
file on the writable data volume.

### Run several loggers on one PC

Loggers on the same PC, such as one for Green and one for Blue, should describe
the same PC. Mount the same two things from the host into each of them:

```yaml
- ${HOME}/.config/p99-logger-client:/pc
- /etc/hostname:/pc-hostname:ro
```

Whichever logger starts first creates `profile.json` in that folder, and the
others use it. They may all start at the same moment.

This `compose.yaml` runs Green and Blue together:

```yaml
x-logger: &logger
  image: ghcr.io/eq-p99-tools/p99-logger-client:latest
  user: "${P99_UID:-1000}:${P99_GID:-1000}"
  command: ["/config/config.json"]
  restart: unless-stopped
  stop_grace_period: 30s
  read_only: true
  cap_drop: [ALL]
  security_opt: [no-new-privileges:true]
  healthcheck:
    test: ["CMD", "/p99-logger-client", "health", "/data/health.json"]
    interval: 30s
    timeout: 5s
    start_period: 90s
    retries: 3
  logging:
    driver: json-file
    options:
      max-size: "10m"
      max-file: "3"

services:
  green:
    <<: *logger
    volumes:
      - ./.local/green/config:/config:ro
      - ./.local/green/data:/data
      - ${HOME}/.config/p99-logger-client:/pc
      - /etc/hostname:/pc-hostname:ro
  blue:
    <<: *logger
    volumes:
      - ./.local/blue/config:/config:ro
      - ./.local/blue/data:/data
      - ${HOME}/.config/p99-logger-client:/pc
      - /etc/hostname:/pc-hostname:ro
```

Create the folders first. Otherwise Docker creates them as root, and the
unprivileged loggers can't write there.

```sh
mkdir -p .local/green/config .local/green/data .local/blue/config .local/blue/data \
  ~/.config/p99-logger-client
cp -n config.example.json .local/green/config/config.json
cp -n config.example.json .local/blue/config/config.json
chmod 600 .local/*/config/config.json
```

Give each configuration its own account, character and `server`, then start both:

```sh
P99_UID=$(id -u) P99_GID=$(id -g) docker compose up -d
docker compose logs | grep "PC profile"
```

Each logger says once at start which profile it uses. One line ends in
`(created)` and the other in `(found)`; later starts all say `(found)`. A line
that begins with `No PC profile` means the shared folder is missing or that
logger can't write to it. Only the logger that creates the profile needs to
write there, but any of them may be the first.

- **Shared:** the hardware, the Windows version, the user name and the computer
  name.
- **Never shared:** the configuration, chat output, health file, `sysinfo` file
  and stream spool. Each logger needs its own data folder.

Loggers in separate Compose projects, or started with `docker run`, work the same
way as long as they mount the same host folder. This repository's `compose.yaml`
already does. Set `P99_PC_DIR` there to use another folder, and use the same one
for every logger.

The login packet also carries the logger's network address, and each container
has its own. To send the PC's address from all of them, you can add
`network_mode: host` to each service on Linux. A configured `stream` then listens
directly on the PC, so give each logger its own port and check the address it
listens on.

### Reconnecting

The collector retries transient failures indefinitely. Each attempt starts a
fresh login. The first wait is `reconnect_seconds` (minimum 10 seconds), then
the wait doubles up to five minutes. The default schedule is **30, 60, 120,
240, 300, 300, … seconds**. Values above 300 start at the cap. Once a session
stays connected for at least the initial wait, the next failure starts over at
that wait. The optional stream stays open during retries.

SIGINT and SIGTERM interrupt a retry wait. For a single attempt use
`CONFIG --world-only` or `CONFIG --duration SECONDS` with a positive integer.
Unknown, repeated, incomplete or conflicting options fail before login.

### Pausing until restart

The continuous collector allows initial zone entry. If its own character
dies or starts a zone transfer, it disconnects and closes the optional
stream. It never opens the destination zone. The SDK may already have sent
the initial transfer response when it reports the transfer. Deaths of other
players and NPCs do not interrupt collection.

The process stays idle so Docker's restart policy cannot log back in.
The health check fails and the health file records `state` as `stopped`
with a `paused` reason of `death` or `zoning`. A confirmed login rejection
(`login_rejected`) or an admission without enough player data to monitor
death (`player_unavailable`) also pauses collection. Check the character or
correct the configuration before running `docker compose restart collector`.
Single-attempt modes exit on these failures. Ordinary output errors still
terminate the process.

Keep the configuration, custom inventory, chat output, health file, health
temporary file (`health.json.tmp` for the example), sysinfo stamp, PC profile,
and stream spool on distinct paths. The collector checks for aliases before opening
outputs.

## Optional log stream

Set `stream` to also serve new records to external consumers over server-sent events.
The JSONL file named by `output` is still written first, with the same bytes as
before. The stream does not read or rewrite that file. It appends a separate
spool and only starts when this object is present.

```json
"stream": {
  "listen": "0.0.0.0:8090",
  "stream_id": "myguild",
  "token": "choose-a-long-secret",
  "spool": "/data/stream.jsonl"
}
```

`GET /v1/streams/myguild` with `Authorization: Bearer <token>` returns
`text/event-stream`. No `Last-Event-ID` follows only records that arrive after
the connection. A numeric `Last-Event-ID` replays later spool rows, then
follows. The token is never written to the JSONL dump or logged.

Each `event: line` has an SSE `id` and JSON data containing `seq`, `file`
(the output basename, or `stdout`), `character`, and the synthesized `line`.
Malformed or future cursors receive `event: reset` with `seq` and `reason`,
then follow live. Save the last processed ID and send it on reconnect. A slow
consumer is disconnected when its 64-record queue fills and can resume from
the spool. Idle connections receive a comment heartbeat every 15 seconds.
There are at most 32 connected clients, including requests awaiting authentication.
Replay reads a fixed file snapshot outside the chat-writer lock, then continues
with queued live records. Startup validation indexes every 256th row in memory.
Resuming at the latest ID goes straight to live delivery.

Guild chat is sent as an EQ log line whose clock is the record's UTC receive
time converted to US Eastern, for example
`[Fri Mar 06 10:13:03 2026] ExamplePlayer tells the guild, '!tod Lord Nagafen'`. Other
channels are sent too, but not in that guild form. `decode_error` rows stay in
the JSONL dump and are left out of the stream.

Publish the listen port yourself when another host must connect. Compose does
not publish it unless you add that mapping. A read-only container can listen;
the spool path has to be on the writable data volume, next to `chat.jsonl`.
Keep the spool as long as you keep the dump. Do not truncate it: sequence
numbers are not reused.

Use a random, unguessable token (for example 32 random bytes encoded as hex).
Tokens must be visible ASCII without spaces, at most 1024 bytes. The endpoint
uses plain HTTP: keep it on a private container network or bind the published
port to `127.0.0.1`; use a TLS reverse proxy for access across an untrusted network.
The spool must be a different file from the JSONL output, health file and config,
including symlink and hard-link aliases. An incomplete final spool row is removed
on startup; malformed complete rows fail startup. Writes are flushed, not fsynced:
this is restart replay, not a power-loss durability guarantee. Spool write errors
are reported through the same failure path as output errors.

## JSONL records

The logger writes the SDK's flat records directly. Each includes a UTC
timestamp, server, character, zone, session ID, message ID, type, and opcode.
Channel messages carry `channel`, `channel_name`, `sender`, `text`, and a
nonempty `target` when present. Consumers should ignore unfamiliar fields
such as `language`, `language_skill`, and `message_type`.

Channel 14 changed from `unknown` to `tell_echo` since the September SDK.
Add `tell_echo` to your filter if you relied on `unknown` to capture it.
A P99 system line without a speaker can now omit `sender`.

[TunnelQuestBot](https://github.com/jamesjamail/TunnelQuestBot) reads the
JSONL file directly. Use `"channels": ["auc", "ooc"]` for auctions and player
link requests. Its Compose setup selects the collector with `P99_LOGGER_IMAGE`
or a per-server override. Set that to the published image tag you want to run.

Successfully decoded records contain readable text without
duplicating the original packet and message bytes. Set `include_raw` to `true`
when collecting reverse-engineering data to add `payload_hex`, `message`, and
`message_hex`.

Item links retain their complete protocol body (45 characters on P99 and 7 on
Quarm), label, item ID, wire byte offsets, and decoded-text byte offsets. Empty
item-link arrays are omitted.
MOTD, guild MOTD, emotes, special messages, and string-table messages are also
logged. Unknown channel IDs are preserved rather than dropped. Malformed recognized communication
packets always produce `decode_error` records with their original bytes.

On P99, auction and OOC have live native coverage. Guild, group, shout, tell, say,
raid, broadcast, GM-say, emote, and unknown channel IDs share the tested
channel decoder but have not all been exercised live. Quarm channel, MOTD,
guild-MOTD, emote, special-message, and formatted-message layouts have offline
tests against structures from the Quarm server source. Live Quarm testing has
exercised chat, tells, and system messages, but not every communication category.

### Item-link positions

Each item link includes `text_start` and `text_end`: the inclusive start and
exclusive end in UTF-8 bytes of its label in the decoded `text` string. These
ranges remain correct when non-UTF-8 wire bytes become replacement characters.
JavaScript consumers must convert UTF-8 byte positions before slicing strings.
For formatted game messages, ranges refer to the individual argument's `text`.

The existing `start` and `end` fields retain their original wire-byte meaning,
including link metadata and delimiters. Use the new fields to display inline
links; do not apply wire offsets to decoded text. All item-link fields remain
available when raw packet logging is disabled.

## Shared networking library

The login, world, zone, transport, chat, command, and validation code lives in
[`eq-network`](https://github.com/eq-p99-tools/eq-network). This repository is a
thin application adapter for JSON configuration, JSONL output, process signals,
health files, and the container image.

Native applications should depend on `eq-network` directly. Its public API
provides `Client`, `ClientConfig`, typed events and commands, structured chat and
item links, cooperative cancellation, and the bundled P99 checksum inventory.
Protocol tools can depend on its smaller transport, login, or game-codec crates.
The shared repository documents how movement, zoning, and later client actions
fit into the command and session architecture.

## Build and release

Before you send a change, read [AGENTS.md](AGENTS.md), also if a coding agent writes
it for you.

Local builds require Rust 1.99 or newer. Run `cargo test --locked --all-targets`
to test the pinned revision. To build the container, run

```sh
docker build -t p99-logger-client .
```

The Docker build checks formatting, runs Rust tests and Clippy, and creates a
stripped static binary in a `scratch` image.
The GitHub Actions workflow builds `linux/amd64`. Pull requests build without
publishing. Merges to `main`, version tags, and manual runs publish
provenance/SBOM-enabled images to
`ghcr.io/eq-p99-tools/p99-logger-client`, tagged by commit. The default branch also
publishes `latest`.

Each `main` build pulls its commit tag back from the registry, verifies
the revision and runs an offline smoke test. If the deployment host cannot
pull from GHCR, download the `p99-logger-client-linux-amd64` artifact within
seven days, unzip it and run `docker load -i p99-logger-client-<sha>.tar.gz`.
Use the loaded `sha-<sha>` image tag in your deployment.

The `eq-network` revision in `Cargo.toml` determines the bundled P99 inventory.
Keep `eq-network-game` on the same revision for typed death and transfer events.
When updating them, regenerate `Cargo.lock` with `cargo check` and commit both files.

## License

Licensed under the [MIT License](LICENSE).
