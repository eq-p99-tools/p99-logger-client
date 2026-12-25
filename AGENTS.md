# Contributing to p99-logger-client with a coding agent

This is what a pull request needs before we merge it. It is written for coding agents and
holds for people too. Read all of it before you write code, then the part of the
[README](README.md) that describes what you change.

In short: a small program around [eq-network](https://github.com/eq-p99-tools/eq-network) that
runs unattended for weeks, loses no message, gives away no secret, and stops rather than do
something its owner did not ask for.

## Before you start

- Look through the open pull requests for the same work. You need no issue: open a pull
  request.
- **A merge to `main` is a release.** It publishes the `latest` image, which running
  collectors take with their next pull. Everything in your pull request must be ready for them.

## Set up

You need Rust 1.99.0 with Clippy and rustfmt. The tests need no server, account or Docker.

```console
rustup toolchain install 1.99.0 --profile minimal -c clippy,rustfmt
cargo +1.99.0 test --locked --all-targets
```

Never connect the program to a public server by yourself, not even for a short test: it logs
in a real character at its owner's risk. Ask your user first, and do it only with their yes.
Otherwise say that the change was not tried live.

## Where a change goes

| Change | Place |
| --- | --- |
| Login, packets, chat decoding, item links, what a server expects | [eq-network](https://github.com/eq-p99-tools/eq-network), first |
| Settings and command line | `src/main.rs`, `src/args.rs` |
| Which files may not be the same file | `src/paths.rs` |
| When to try again, and when to stop until a restart | `src/retry.rs`, `src/pause.rs` |
| The PC the program describes, one file shared by all loggers on it | `src/profile.rs`, `src/identity.rs` |
| The stream for other programs | `src/stream.rs` |

To take a newer eq-network, move both of its lines in `Cargo.toml` to the same commit on its
`main`, build once without `--locked`, commit `Cargo.lock` too, and say what the new commits
change for a running collector.

## How the program must behave

1. **Records are an interface.** Other programs read the JSONL file and the stream. Add
   fields, but don't rename, remove or give a new meaning to one without saying so at the top
   of the pull request and in the README.
2. **Drop nothing in silence.** What can't be decoded becomes a `decode_error` record, and an
   unknown channel is kept as unknown.
3. **Never write a secret.** Passwords and tokens stay in `Zeroizing` values and appear in no
   log, record, error or health file. Never print a whole configuration.
4. **Stop rather than act.** The program stays at the character's place. Death, a zone transfer
   or a rejected login pause it until a restart. Don't add a way for it to log in again after
   such a pause, or to move or speak on its own.
5. **Never press a server.** Only a lost connection or another passing failure is tried again
   with a new login, and each wait is longer, as `src/retry.rs` says. Don't shorten the
   shortest wait.
6. **Refuse bad settings before anything is opened.** Unknown or conflicting settings and
   options, and two outputs that are the same file, are errors before the login. A new file the
   program writes belongs in the list in `src/paths.rs`.
7. **Old configurations keep working.** A new setting is optional, and leaving it out changes
   nothing.
8. **It runs in an empty container**: a read-only file system except the data volume, no shell,
   no certificates, an unprivileged user.
9. **One general rule in one place.** Correct the rule that is wrong. Don't add a second special
   case beside a first.

## Code and tests

- Follow the module you are in. `unsafe` is forbidden. Think twice before you add a dependency.
- A comment says what the rule is and what it rests on, not the history of the change.
- **Prove each test.** Break the rule, see the test fail for the right reason, then restore it.
  A bug fix needs a test that fails with the old behaviour.
- Use made-up names, messages and packets, temporary files and the loopback address. Pass the
  time in where the code takes it.
- Test the failure too: a full or slow reader, a file cut short, a restart in the middle, a
  wrong token.
- Do not weaken, delete or ignore a test to get a pass.

## Checks to run

```console
cargo +1.99.0 fmt --all --check
cargo +1.99.0 test --locked --all-targets
cargo +1.99.0 clippy --locked --all-targets -- -D warnings
```

The Docker build runs the same three. If you change the `Dockerfile`, `compose.yaml` or a
dependency, also run `docker build -t p99-logger-client .`. The automatic check of a pull
request is that build. On a first pull request it waits for a maintainer, so run the checks
yourself.

## The pull request

Make one topic complete, with its tests and the README. Leave out unrelated clean-ups,
formatting and dependency updates. Keep it a draft until the checks pass.

The title says what changes for the person who runs a collector, as in "Pause the logger on
death, transfers and rejected credentials". The description is short and in plain words:

1. **What was wrong**, and the cause.
2. **What changes**, in the records, the settings and the files, and what stays as it was.
3. **What a running collector does** when it takes the new image, and whether its owner must act.
4. **Tests and checks**: what is new, what you ran, on which system, with the result.
5. **Not checked**, such as a live login.

Only write what you did. "Not run" is a fine answer.

## Never commit or post

- Configurations, chat logs, packet captures, or anything out of `.local/`.
- Account, character and other players' names, chat, passwords, tokens or addresses.
- Files of the game.
- Code copied from any other project, whatever its license, or decompiled code. Read how it
  behaves, then write your own. Using a project as a dependency is fine.
- Your own machine's paths, or links to agent sessions and chats, also in commit messages.
