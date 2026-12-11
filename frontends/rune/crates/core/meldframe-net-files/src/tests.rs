use super::*;
use meldframe_app_model::FilesOp;

fn seg(raw: &str) -> String {
    raw.replace('/', "%2F").replace(' ', "%20")
}

fn of(request: FilesRequest) -> FilesCall {
    files_call(&request, seg).expect("a request")
}

fn is_wire(action: &Action) -> Option<&FilesAnswer> {
    match action {
        Action::Wire {
            wire: Wire::Files { answer },
        } => Some(answer),
        _ => None,
    }
}

#[test]
fn the_list_is_asked_a_page_at_a_time_with_the_cursor_as_one_encoded_value() {
    let c = of(FilesRequest::FetchPage { after: None });
    assert_eq!(
        (c.method, c.path.as_str(), c.body),
        (Method::Get, "/v1/files?limit=50", None)
    );
    let c = of(FilesRequest::FetchPage {
        after: Some("17:a b".into()),
    });
    assert_eq!(c.path, "/v1/files?limit=50&after=17:a%20b");
}

#[test]
fn a_create_carries_the_title_only_when_there_is_one() {
    let c = of(FilesRequest::Create { title: None });
    assert_eq!(
        (c.method, c.path.as_str(), c.body.as_deref()),
        (Method::Post, "/v1/files", Some("{}"))
    );
    let c = of(FilesRequest::Create {
        title: Some("Landing".into()),
    });
    assert_eq!(c.body.as_deref(), Some(r#"{"title":"Landing"}"#));
}

#[test]
fn a_rename_always_names_the_title_and_a_cleared_one_is_null() {
    let c = of(FilesRequest::Rename {
        id: "a b".into(),
        title: None,
    });
    assert_eq!(
        (c.method, c.path.as_str()),
        (Method::Patch, "/v1/files/a%20b")
    );
    assert_eq!(c.body.as_deref(), Some(r#"{"title":null}"#));
    let c = of(FilesRequest::Rename {
        id: "a".into(),
        title: Some("T".into()),
    });
    assert_eq!(c.body.as_deref(), Some(r#"{"title":"T"}"#));
}

#[test]
fn a_delete_is_a_delete_of_the_one_encoded_id_with_no_body() {
    let c = of(FilesRequest::Delete { id: "x/y".into() });
    assert_eq!(
        (c.method, c.path.as_str(), c.body),
        (Method::Delete, "/v1/files/x%2Fy", None)
    );
}

#[test]
fn opening_a_file_is_the_shells_and_asks_nothing_of_the_network() {
    assert!(files_call(&FilesRequest::Open { id: "a".into() }, seg).is_none());
    let _ = FilesOp::Show {};
}

#[test]
fn each_answer_and_the_lack_of_one_goes_back_as_a_wire_with_its_route_and_key() {
    let c = of(FilesRequest::Rename {
        id: "a".into(),
        title: None,
    });
    let FilesAnswer::Renamed { id, status, body } = is_wire(&c.failure).cloned().expect("a wire")
    else {
        panic!("the route of a rename");
    };
    assert_eq!((id.as_str(), status, body.as_str()), ("a", 0, ""));
    let got = (c.answer)(409, "{}".into());
    assert_eq!(
        is_wire(&got),
        Some(&FilesAnswer::Renamed {
            id: "a".into(),
            status: 409,
            body: "{}".into()
        })
    );
    let c = of(FilesRequest::FetchPage {
        after: Some("c".into()),
    });
    assert_eq!(
        is_wire(&c.failure),
        Some(&FilesAnswer::Page {
            after: Some("c".into()),
            status: 0,
            body: String::new()
        })
    );
}
