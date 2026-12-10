//! Shared helpers of the file list tests (ADR-0029, slice 2): the answers the server gives, written as the shell hands them over.
#![allow(dead_code)]

use crate::common::Loopback;
use meldframe_app::{Action, Effect, FileRow, FilesAnswer, FilesOp, FilesRequest, Wire};
use serde_json::{Value, json};

pub const T: u64 = 1_700_000_000_000;

pub fn op(l: &mut Loopback, op: FilesOp) -> Vec<Effect> {
    l.send(Action::Files { op })
}

pub fn answer(l: &mut Loopback, answer: FilesAnswer) -> Vec<Effect> {
    l.send(Action::Wire {
        wire: Wire::Files { answer },
    })
}

/// The requests among the effects.
pub fn requests(fx: &[Effect]) -> Vec<FilesRequest> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Files { request } => Some(request.clone()),
            _ => None,
        })
        .collect()
}

/// A file as the list route writes it: exactly `id`, `title`, `seq`, `createdAt`, `updatedAt`.
pub fn file(id: &str, title: Option<&str>, n: u64) -> Value {
    json!({"id": id, "title": title, "seq": n, "createdAt": T + n, "updatedAt": T + n + 1})
}

pub fn page_body(files: Vec<Value>, next: Option<&str>) -> String {
    match next {
        Some(next) => json!({"files": files, "next": next}).to_string(),
        None => json!({"files": files}).to_string(),
    }
}

pub fn page(l: &mut Loopback, after: Option<&str>, body: String) -> Vec<Effect> {
    answer(
        l,
        FilesAnswer::Page {
            after: after.map(String::from),
            status: 200,
            body,
        },
    )
}

/// The page shown and answered with `files`.
pub fn listed(l: &mut Loopback, files: Vec<Value>, next: Option<&str>) {
    op(l, FilesOp::Show {});
    page(l, None, page_body(files, next));
}

pub fn rows(l: &Loopback) -> Vec<FileRow> {
    l.app.state().files.rows.clone()
}

pub fn ids(l: &Loopback) -> Vec<String> {
    rows(l).into_iter().map(|r| r.id).collect()
}

pub fn error_body(code: &str) -> String {
    json!({"error": {"code": code, "message": "x", "retryable": false}}).to_string()
}
