//! `Range` and `If-Range`: one byte range of a file, honoured exactly, and refused or ignored the way the standard says.

mod common;
use common::{Fixture, assert_headers};

/// A file whose every byte says where it is, so a wrong offset shows at once.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i.wrapping_mul(7) % 251) as u8).collect()
}

const PATH: &str = "/assets/data-Ab12Cd34.bin";
const LEN: usize = 200_000;

async fn fixture() -> (Fixture, common::Server) {
    let fixture = Fixture::new();
    fixture.write("assets/data-Ab12Cd34.bin", pattern(LEN));
    fixture.write("assets/empty-Ab12Cd34.bin", b"");
    let server = fixture.serve().await;
    (fixture, server)
}

async fn part(server: &common::Server, range: &str) -> common::Reply {
    server.get_with(PATH, &[("Range", range)]).await
}

#[tokio::test]
async fn a_closed_range_is_206_with_exactly_those_bytes() {
    let (_f, server) = fixture().await;
    let reply = part(&server, "bytes=10-19").await;
    assert_eq!(reply.status, 206);
    assert_eq!(reply.body, pattern(LEN)[10..20]);
    assert_eq!(
        reply.header("content-range"),
        Some(format!("bytes 10-19/{LEN}").as_str())
    );
    assert_eq!(reply.header("content-length"), Some("10"));
    assert_eq!(reply.header("accept-ranges"), Some("bytes"));
    assert_eq!(
        reply.header("content-type"),
        Some("application/octet-stream")
    );
    assert_headers(&reply, false, "206");
}

#[tokio::test]
async fn open_ended_and_suffix_ranges() {
    let (_f, server) = fixture().await;
    let all = pattern(LEN);
    let reply = part(&server, &format!("bytes={}-", LEN - 5)).await;
    assert_eq!(
        (reply.status, reply.body.as_slice()),
        (206, &all[LEN - 5..])
    );
    let reply = part(&server, "bytes=-7").await;
    assert_eq!(
        (reply.status, reply.body.as_slice()),
        (206, &all[LEN - 7..])
    );
    assert_eq!(
        reply.header("content-range"),
        Some(format!("bytes {}-{}/{LEN}", LEN - 7, LEN - 1).as_str())
    );
    // A suffix longer than the file is the whole file, as a 206.
    let reply = part(&server, &format!("bytes=-{}", LEN * 2)).await;
    assert_eq!((reply.status, reply.body.len()), (206, LEN));
    assert_eq!(
        reply.header("content-range"),
        Some(format!("bytes 0-{}/{LEN}", LEN - 1).as_str())
    );
    // An end past the file is cut to the last byte.
    let reply = part(&server, &format!("bytes=100-{}", LEN * 3)).await;
    assert_eq!((reply.status, reply.body.len()), (206, LEN - 100));
    assert_eq!(reply.body, all[100..]);
}

#[tokio::test]
async fn ranges_across_the_read_size_arrive_whole() {
    let (_f, server) = fixture().await;
    let all = pattern(LEN);
    // Around 64 KiB, the size of one read, and across several.
    for (a, b) in [
        (0, 65_535),
        (0, 65_536),
        (65_535, 65_536),
        (65_536, 131_071),
        (1, 131_073),
        (65_000, 199_999),
    ] {
        let reply = part(&server, &format!("bytes={a}-{b}")).await;
        assert_eq!(reply.status, 206, "{a}-{b}");
        assert!(reply.body == all[a..=b], "{a}-{b}: the bytes differ");
        assert_eq!(
            reply.header("content-length"),
            Some((b - a + 1).to_string().as_str())
        );
    }
}

#[tokio::test]
async fn a_single_byte_and_the_last_byte() {
    let (_f, server) = fixture().await;
    let all = pattern(LEN);
    for at in [0usize, 1, LEN - 1] {
        let reply = part(&server, &format!("bytes={at}-{at}")).await;
        assert_eq!((reply.status, reply.body.as_slice()), (206, &all[at..=at]));
    }
}

#[tokio::test]
async fn a_range_that_starts_past_the_end_is_416_with_the_length() {
    let (_f, server) = fixture().await;
    for range in [
        format!("bytes={LEN}-"),
        format!("bytes={}-{}", LEN + 10, LEN + 20),
        "bytes=99999999999-".to_string(),
        "bytes=-0".to_string(),
    ] {
        let reply = part(&server, &range).await;
        assert_eq!(reply.status, 416, "{range}");
        assert_eq!(
            reply.header("content-range"),
            Some(format!("bytes */{LEN}").as_str()),
            "{range}"
        );
        assert_headers(&reply, false, &range);
        assert_eq!(reply.header("cache-control"), Some("no-store"), "{range}");
    }
}

#[tokio::test]
async fn a_range_the_server_does_not_honour_is_ignored_and_the_whole_file_comes() {
    let (_f, server) = fixture().await;
    for range in [
        "bytes=0-1,5-9",
        "bytes=0-1, 5-",
        "items=0-5",
        "bytes=",
        "bytes=-",
        "bytes=abc-def",
        "bytes=5-3",
        "bytes=-x",
        "bytes=1-x",
        "bytes=0x10-0x20",
        "bytes=+1-2",
        "bytes=1.5-3",
        "garbage",
        "",
        "bytes 0-5",
    ] {
        let reply = part(&server, range).await;
        assert_eq!(reply.status, 200, "{range:?}");
        assert_eq!(reply.body.len(), LEN, "{range:?}");
        assert_eq!(reply.header("content-range"), None, "{range:?}");
    }
}

#[tokio::test]
async fn a_number_too_big_for_the_file_is_not_a_crash() {
    let (_f, server) = fixture().await;
    let huge = "9".repeat(60);
    for range in [
        format!("bytes={huge}-"),
        format!("bytes=0-{huge}"),
        format!("bytes=-{huge}"),
    ] {
        let reply = part(&server, &range).await;
        assert!(
            [200, 206, 416].contains(&reply.status),
            "{range}: {}",
            reply.status
        );
        assert_headers(&reply, false, "huge range");
    }
}

#[tokio::test]
async fn any_range_of_an_empty_file_is_416_and_no_range_is_200() {
    let fixture = Fixture::new();
    fixture.write("assets/empty-Ab12Cd34.bin", b"");
    let server = fixture.serve().await;
    let path = "/assets/empty-Ab12Cd34.bin";
    let whole = server.get(path).await;
    assert_eq!((whole.status, whole.body.len()), (200, 0));
    assert_eq!(whole.header("content-length"), Some("0"));
    for range in ["bytes=0-", "bytes=0-0", "bytes=-1"] {
        let reply = server.get_with(path, &[("Range", range)]).await;
        assert_eq!(reply.status, 416, "{range}");
        assert_eq!(reply.header("content-range"), Some("bytes */0"), "{range}");
    }
}

#[tokio::test]
async fn head_with_a_range_has_the_headers_of_the_part_and_no_body() {
    let (_f, server) = fixture().await;
    let reply = server
        .request("HEAD", PATH, &[("Range", "bytes=100-199")])
        .await;
    assert_eq!(reply.status, 206);
    assert!(reply.body.is_empty());
    assert_eq!(reply.header("content-length"), Some("100"));
    assert_eq!(
        reply.header("content-range"),
        Some(format!("bytes 100-199/{LEN}").as_str())
    );
    let reply = server
        .request("HEAD", PATH, &[("Range", &format!("bytes={LEN}-"))])
        .await;
    assert_eq!(reply.status, 416);
    assert!(reply.body.is_empty());
}

#[tokio::test]
async fn if_range_with_the_tag_gives_the_part_and_with_another_gives_the_whole() {
    let (_f, server) = fixture().await;
    let tag = server.get(PATH).await.header("etag").unwrap().to_string();
    let same = server
        .get_with(PATH, &[("Range", "bytes=0-9"), ("If-Range", &tag)])
        .await;
    assert_eq!((same.status, same.body.len()), (206, 10));
    let other = server
        .get_with(PATH, &[("Range", "bytes=0-9"), ("If-Range", "\"stale\"")])
        .await;
    assert_eq!((other.status, other.body.len()), (200, LEN));
    let weak = server
        .get_with(
            PATH,
            &[("Range", "bytes=0-9"), ("If-Range", &format!("W/{tag}"))],
        )
        .await;
    assert_eq!(
        (weak.status, weak.body.len()),
        (200, LEN),
        "If-Range needs the strong tag"
    );
    let date = server
        .get_with(
            PATH,
            &[
                ("Range", "bytes=0-9"),
                ("If-Range", "Wed, 21 Oct 2015 07:28:00 GMT"),
            ],
        )
        .await;
    assert_eq!(
        (date.status, date.body.len()),
        (200, LEN),
        "a date is not understood, so the whole file"
    );
}

#[tokio::test]
async fn a_range_on_a_validated_request_is_a_304_first() {
    let (_f, server) = fixture().await;
    let tag = server.get(PATH).await.header("etag").unwrap().to_string();
    let reply = server
        .get_with(PATH, &[("Range", "bytes=0-9"), ("If-None-Match", &tag)])
        .await;
    assert_eq!(reply.status, 304);
    assert!(reply.body.is_empty());
}
