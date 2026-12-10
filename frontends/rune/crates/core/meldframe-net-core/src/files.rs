//! The requests of the file list page (ADR-0029, slice 2): `meldframe-net-files` writes them, this turns each into the shell's `Call`.

use crate::paths::segment;
use crate::request::Method;
use crate::routes::Call;
use meldframe_app_model::FilesRequest;
use meldframe_net_files::{Verb, files_call};

/// The request a files effect stands for, or `None` for `FilesRequest::Open`, which is the shell's own.
pub(crate) fn call(request: &FilesRequest) -> Option<Call> {
    let c = files_call(request, segment)?;
    let method = match c.verb {
        Verb::Get => Method::Get,
        Verb::Post => Method::Post,
        Verb::Patch => Method::Patch,
        Verb::Delete => Method::Delete,
    };
    Some(Call {
        method,
        path: c.path,
        body: c.body,
        answer: c.answer,
        failure: c.failure,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_files_request_is_a_call_with_its_method_and_open_is_none() {
        let id = || "a b".to_string();
        let cases = [
            (
                FilesRequest::FetchPage { after: None },
                Method::Get,
                "/v1/files?limit=50",
            ),
            (
                FilesRequest::Create { title: None },
                Method::Post,
                "/v1/files",
            ),
            (
                FilesRequest::Rename {
                    id: id(),
                    title: None,
                },
                Method::Patch,
                "/v1/files/a%20b",
            ),
            (
                FilesRequest::Delete { id: id() },
                Method::Delete,
                "/v1/files/a%20b",
            ),
        ];
        for (request, method, path) in cases {
            let c = call(&request).expect("a call");
            assert_eq!((c.method, c.path.as_str()), (method, path), "{request:?}");
        }
        assert!(call(&FilesRequest::Open { id: id() }).is_none());
    }
}
