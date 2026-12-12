<p align="center">
  <img src="./recourse-logo.svg" alt="Recourse" width="560">
</p>

<p align="center">
  <strong>Versioned failure contracts for Rust services.</strong><br>
  Give public failures stable codes and typed evidence. Check changes in CI.
</p>

<p align="center">
  <a href="https://github.com/zsumz/recourse/actions/workflows/ci.yml"><img src="https://github.com/zsumz/recourse/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

## Install

```sh
cargo add recourse@=1.0.1
cargo add recourse-axum@=1.0.1  # For Axum services
```

## From Rust to a checked contract

### Declare the failure

The [Dispatch declaration](./reference/dispatch-diagnostics/src/problem/job_not_found.rs)
gives `DSP-1003` a typed job ID and an HTTP status of `404`.

```rust
#[derive(Debug, Serialize, JsonSchema)]
pub struct JobNotFoundEvidence {
    pub job_id: JobId,
}

impl PublicEvidence for JobNotFoundEvidence {}

#[derive(Debug)]
pub enum JobNotFound {}

impl DiagnosticType for JobNotFound {
    type Catalog = DispatchCatalog;
    type Evidence = JobNotFoundEvidence;

    const NUMBER: CodeNumber = CodeNumber::new(1003);
    const TITLE: &'static str = "Job not found";
    const DETAIL: &'static str = "No job exists for the supplied identifier.";
    const SUGGESTIONS: &'static [&'static str] = &["Check the job identifier."];
    const DOCS: &'static str = "Verify the identifier before retrying.";
}

impl HttpProblemType for JobNotFound {
    type Policy = Fixed<404>;
}
```

Register the problem in the [catalog](./reference/dispatch-diagnostics/src/catalog.rs)
and map the missing-job error at the [Axum boundary](./reference/dispatch-api-axum/src/jobs.rs).

```rust
// At startup
let catalog = Catalog::<DispatchCatalog>::builder()
    .problem::<JobNotFound>()
    .build()?;

// In LookupJobError::into_response for a missing job
defer_failure(move |problems: &ProblemContext<DispatchCatalog>| {
    problems.problem::<JobNotFound>(JobNotFoundEvidence { job_id })
})
```

### See it over HTTP

Start Dispatch from the repository root.

```sh
cargo run --locked -p dispatch-api-axum
```

In a second terminal, request an unknown job.

```sh
curl --include \
  --header 'Authorization: Bearer dispatch-demo' \
  http://127.0.0.1:3000/jobs/job_01K00000000000000000000000
```

The `404` response is an RFC 9457 Problem. Its body includes these fields.

```json
{
  "type": "https://dispatch.invalid/problems/DSP-1003",
  "title": "Job not found",
  "status": 404,
  "code": "DSP-1003",
  "evidence": {
    "job_id": "job_01K00000000000000000000000"
  }
}
```

`PrivateReport` carries source errors to your application reporter. The HTTP
response exposes the evidence you explicitly mark as public.

### Catch a breaking change

Export the catalog and check it against Dispatch’s [committed lock](./diagnostics/catalog.lock).

```sh
mkdir -p target
cargo run --locked --quiet -p dispatch-catalog > target/dispatch-catalog.json

cargo run --locked --quiet -p recourse-cli -- check \
  --current target/dispatch-catalog.json \
  --lock diagnostics/catalog.lock
```

In the generated catalog, find `DSP-1003`. Add `"trace_id": {"type": "string"}` to
`evidence_schema.properties` and `"trace_id"` to `evidence_schema.required`.
Rerun `check`.

```text
error[REC-COMPAT-013]: Existing emitters may not provide the new field.
  diagnostic  DSP-1003
  path        evidence_schema.properties.trace_id
  previous    absent
  current     required

Make it optional or mint a new code.
```

For your own catalog, install the [CLI](./crates/recourse-cli/) and run
`cargo recourse accept` to create the lock. Commit it and run `cargo recourse check` in CI.

## Packages

| Crate | Role |
| --- | --- |
| [`recourse`](./crates/recourse/) | Framework-neutral contracts for HTTP problems, operation failures, and health findings. |
| [`recourse-axum`](./crates/recourse-axum/) | Axum request context and Problem Details responses. |
| [`recourse-cli`](./crates/recourse-cli/) | Catalog locks, compatibility checks, and generated diagnostic docs. |

## Contributing

Run `scripts/check` for the repository and packaged-consumer checks.
The HTTP smoke tests require Node.js 22.18 or newer.

[Changelog](./CHANGELOG.md) · [Contributing guide](./CONTRIBUTING.md) ·
[Support](./SUPPORT.md) · [Security](./SECURITY.md) · [Releasing](./RELEASING.md) ·
[MIT License](./LICENSE)
