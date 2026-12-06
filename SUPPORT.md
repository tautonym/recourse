# Support policy

## Release support

The newest published stable release line receives fixes. Stable releases
follow Cargo's SemVer rules. Use the same version for each Recourse crate in
your application.

```toml
recourse = "=1.0.0"
recourse-axum = "=1.0.0"
```

The [changelog](./CHANGELOG.md) documents prerelease history and migration
from the release candidates to 1.0.

## Protocol compatibility

Cargo source compatibility and Recourse catalog compatibility are separate
contracts:

- Cargo versions govern whether Rust source can update safely.
- `catalog.lock` governs public diagnostic identities, schemas, HTTP policy,
  reservations, retirements, and replacement history.

Updating the crate without accepting a changed catalog does not rewrite the
application's failure contract. Run `cargo recourse check` in CI and review any
`REC-COMPAT-*` finding before updating the lock.

## Rust versions

The current MSRV is Rust 1.96. CI tests that toolchain and the current stable
toolchain. Any MSRV increase requires a release-version change and changelog
entry.

## Getting help

Use [GitHub issues](https://github.com/zsumz/recourse/issues) for reproducible
bugs and focused feature discussions. Use the private process in
[SECURITY.md](./SECURITY.md) for suspected vulnerabilities.
