//! Receive-side conformance fixtures for Retry-After and Allow.

use http::{
    HeaderMap, HeaderName, HeaderValue, StatusCode,
    header::{ALLOW, RETRY_AFTER},
};

use crate::{
    catalog::{Catalog, CatalogSpec, CodeNumber},
    diagnostic::{DiagnosticType, NoEvidence},
    http::{HttpPolicy, HttpProblemType, MethodNotAllowed, RetryAfterPolicy},
};

use super::{
    DecodeLimits, ProblemClassification, ProtocolIssue, ReceivedProblem, TypedProblemError,
};

enum TestCatalog {}

impl CatalogSpec for TestCatalog {
    const NAME: &'static str = "client-header-conformance";
    const PREFIX: &'static str = "CLI";
    const TYPE_BASE: &'static str = "https://client.invalid/problems/";
}

macro_rules! diagnostic {
    ($name:ident, $number:literal, $policy:ty) => {
        enum $name {}

        impl DiagnosticType for $name {
            type Catalog = TestCatalog;
            type Evidence = NoEvidence;

            const NUMBER: CodeNumber = CodeNumber::new($number);
            const TITLE: &'static str = stringify!($name);
            const DETAIL: &'static str = "HTTP conformance test diagnostic.";
            const SUGGESTIONS: &'static [&'static str] = &[];
            const DOCS: &'static str = "HTTP conformance test diagnostic.";
        }

        impl HttpProblemType for $name {
            type Policy = $policy;
        }
    };
}

diagnostic!(RateLimited, 2, RetryAfterPolicy<429>);
diagnostic!(Unavailable, 3, RetryAfterPolicy<503>);
diagnostic!(UnsupportedMethod, 4, MethodNotAllowed);

fn catalog() -> Catalog<TestCatalog> {
    Catalog::<TestCatalog>::builder()
        .problem::<RateLimited>()
        .problem::<Unavailable>()
        .problem::<UnsupportedMethod>()
        .build()
        .unwrap_or_else(|error| panic!("test catalog must build: {error}"))
}

fn received(body: &[u8], status: StatusCode, headers: &HeaderMap) -> ReceivedProblem {
    ReceivedProblem::from_slice(status, headers, body, DecodeLimits::default())
        .unwrap_or_else(|error| panic!("test Problem must decode: {error}"))
}

#[test]
fn retry_after_requires_one_delay_or_date_on_both_statuses() {
    fn assert_retry_after<D: HttpProblemType>() {
        for valid in [
            "0",
            "30",
            " \t00120\t ",
            "18446744073709551616",
            "Sun, 06 Nov 1994 08:49:37 GMT",
            "Sunday, 06-Nov-94 08:49:37 GMT",
            "Sun Nov  6 08:49:37 1994",
        ] {
            assert_header_conformant::<D>(&RETRY_AFTER, &[valid]);
        }
        for malformed in [
            "",
            "not-a-delay-or-date",
            "-1",
            "+1",
            "1.5",
            "1 2",
            "1, 2",
            "Sun, 31 Feb 1994 08:49:37 GMT",
        ] {
            assert_header_mismatch::<D>(&RETRY_AFTER, &[malformed]);
        }
        assert_header_mismatch::<D>(&RETRY_AFTER, &["30", "30"]);
        assert_header_mismatch::<D>(&RETRY_AFTER, &["Sun, 06 Nov 1994 08:49:37 GMT", "30"]);
    }

    assert_retry_after::<RateLimited>();
    assert_retry_after::<Unavailable>();
}

#[test]
fn allow_checks_every_method_in_one_or_more_fields() {
    for valid in [
        &["GET"][..],
        &["POST, GET, CUSTOM-METHOD"],
        &["GET", "POST, HEAD"],
        &["GET, ,\tGET,\tpost ", ""],
    ] {
        assert_header_conformant::<UnsupportedMethod>(&ALLOW, valid);
    }
    for malformed in [
        &[""][..],
        &[", ,"],
        &["GET POST"],
        &["GET, \"POST\""],
        &["GET", "BAD/METHOD"],
    ] {
        assert_header_mismatch::<UnsupportedMethod>(&ALLOW, malformed);
    }
}

#[test]
fn absent_policy_headers_report_only_the_missing_header() {
    fn assert_missing<D: HttpProblemType>(header: &HeaderName) {
        let problem = received_with_policy::<D>(header, &[]);
        let catalog = catalog();
        let ProblemClassification::Known(known) = catalog.classify(&problem) else {
            panic!("known code must classify");
        };

        assert!(!known.is_conformant());
        assert!(matches!(
            known.catalog_issues(),
            [ProtocolIssue::MissingRequiredHeader { header: actual }] if actual == header.as_str()
        ));
        assert!(matches!(
            problem.try_as::<D>(),
            Err(TypedProblemError::MissingRequiredHeader { header: actual }) if actual == header.as_str()
        ));
    }

    assert_missing::<RateLimited>(&RETRY_AFTER);
    assert_missing::<Unavailable>(&RETRY_AFTER);
    assert_missing::<UnsupportedMethod>(&ALLOW);
}

fn received_with_policy<D: HttpProblemType>(
    header: &HeaderName,
    values: &[&'static str],
) -> ReceivedProblem {
    let mut headers = HeaderMap::new();
    for value in values {
        headers.append(header, HeaderValue::from_static(value));
    }
    let status = StatusCode::from_u16(D::Policy::STATUS)
        .unwrap_or_else(|error| panic!("test policy must set a valid status: {error}"));
    let code = format!("CLI-{}", D::NUMBER);
    let body = format!(
        r#"{{"type":"https://client.invalid/problems/{code}","code":"{code}","vendor":"kept"}}"#
    );
    received(body.as_bytes(), status, &headers)
}

fn assert_header_conformant<D: HttpProblemType>(header: &HeaderName, values: &[&'static str]) {
    let problem = received_with_policy::<D>(header, values);
    let catalog = catalog();
    let ProblemClassification::Known(known) = catalog.classify(&problem) else {
        panic!("known code must classify");
    };

    assert!(
        known.is_conformant(),
        "{values:?}: {:?}",
        known.catalog_issues(),
    );
    assert!(problem.try_as::<D>().is_ok_and(|typed| typed.is_some()));
}

fn assert_header_mismatch<D: HttpProblemType>(header: &HeaderName, values: &[&'static str]) {
    let problem = received_with_policy::<D>(header, values);
    let catalog = catalog();
    let ProblemClassification::Known(known) = catalog.classify(&problem) else {
        panic!("known code must classify");
    };

    assert!(problem.raw().contains_key("vendor"));
    assert!(problem.protocol_issues().is_empty());
    assert!(
        problem
            .headers()
            .get_all(header)
            .iter()
            .map(HeaderValue::as_bytes)
            .eq(values.iter().map(|value| value.as_bytes())),
        "malformed header values should remain inspectable",
    );
    assert!(!known.is_conformant(), "{values:?}");
    assert!(matches!(
        known.catalog_issues(),
        [ProtocolIssue::RequiredHeaderMismatch { header: actual, .. }] if actual == header.as_str()
    ));
    assert!(matches!(
        problem.try_as::<D>(),
        Err(TypedProblemError::RequiredHeaderMismatch { header: actual, .. })
            if actual == header.as_str()
    ));
}
