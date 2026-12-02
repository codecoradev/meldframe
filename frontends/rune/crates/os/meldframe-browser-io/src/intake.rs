//! What a pasted or dropped file must pass before it is read and uploaded, and what the server's answer is called: plain Rust, so
//! it is tested natively and the browser adapter only carries the bytes.
//!
//! The page's word about a file (its size, its type) is a claim, used to save reading what is plainly too large and never as the
//! answer: the bytes that were read are counted again ([`check_read`]), and the server, which reads the bytes and not the claim,
//! decides the type and the size for good. The words are the ones a person reads; the codes are the server's
//! (`docs/error-codes.md`, "Asset codes").

use meldframe_protocol::{MAX_ASSET_BYTES, is_asset_id};
use meldframe_text::identifier;

/// The most bytes of one upload: the server's limit, from the one place it is written.
pub const MAX_UPLOAD_BYTES: usize = MAX_ASSET_BYTES;

/// The code of a 200 whose body is not the answer of an upload; it has words of its own, and the server never says it.
const UNREADABLE_ANSWER: &str = "unreadable_answer";

/// Why a file was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The paste or the drop held no file.
    NothingGiven,
    /// More than one file: one image fills one shape.
    TooMany,
    /// Nothing is selected, or several are: there is no one shape for the image to fill.
    NoTarget,
    Empty,
    TooLarge,
    /// The browser could not read the file.
    Unreadable,
    /// The server did not answer (or a gateway in front of it said so).
    NotAnswered,
    /// The server refused, with its code, or answered something that is not an asset.
    Server {
        code: String,
    },
}

impl Refusal {
    /// The words the person reads. A code from the server is text from outside (U9): it is made safe and short before it is shown.
    pub fn words(&self) -> String {
        let mib = MAX_UPLOAD_BYTES / (1024 * 1024);
        match self {
            Refusal::NothingGiven => "There is no file to take.".into(),
            Refusal::TooMany => "Drop one image at a time.".into(),
            Refusal::NoTarget => "Select one shape or frame first: the image fills it.".into(),
            Refusal::Empty => "The file is empty.".into(),
            Refusal::TooLarge => format!("The image is too large: the most is {mib} MiB."),
            Refusal::Unreadable => "The browser could not read the file.".into(),
            Refusal::NotAnswered => "The server did not answer.".into(),
            Refusal::Server { code } => match code.as_str() {
                "asset_too_large" => Refusal::TooLarge.words(),
                "asset_type_refused" => {
                    "Only PNG, JPEG, WebP and GIF images are taken; SVG is not.".into()
                }
                "quota_storage" => "The workspace has no room for this image.".into(),
                "invalid" => "The server could not read the image.".into(),
                "unavailable" => "The server could not store the image. Try again later.".into(),
                UNREADABLE_ANSWER => "The server's answer to the upload could not be read.".into(),
                other => format!(
                    "The server refused the image ({}).",
                    identifier(other, 40, 160)
                ),
            },
        }
    }
}

/// Whether the files of a paste or a drop may go on to be read: `claimed` is what the page says of each file's size (`None` for a
/// size it does not give, or one that is not a size), and `selected` is how many nodes are selected. The order of the refusals is
/// the order a person would fix them in: a file, one file, one shape, a file that is not empty and not too large.
pub fn plan(claimed: &[Option<f64>], selected: usize) -> Result<(), Refusal> {
    match claimed {
        [] => return Err(Refusal::NothingGiven),
        [_, _, ..] => return Err(Refusal::TooMany),
        [_] => {}
    }
    if selected != 1 {
        return Err(Refusal::NoTarget);
    }
    match claimed[0] {
        Some(size) if size.is_finite() && size >= 0.0 => {
            if size == 0.0 {
                Err(Refusal::Empty)
            } else if size > MAX_UPLOAD_BYTES as f64 {
                Err(Refusal::TooLarge)
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// The bytes that were read, counted: not the page's claim. The read stops one byte past the limit, so a file over it is seen to be.
pub fn check_read(len: usize) -> Result<(), Refusal> {
    match len {
        0 => Err(Refusal::Empty),
        n if n > MAX_UPLOAD_BYTES => Err(Refusal::TooLarge),
        _ => Ok(()),
    }
}

/// The id of the asset an upload made, from the server's answer, or why not. A 200 with an id that is not the shape of an asset id
/// is not trusted: the id goes into a command and a path. An asset that was uploaded stays in the workspace if the fill that
/// follows is refused (the node was deleted meanwhile, the file went read-only): nothing deletes an asset, and the same bytes
/// give the same id, so a second try does not make a second copy.
pub fn of_answer(status: u16, body: &str) -> Result<String, Refusal> {
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    if status == 200 {
        return match value.get("id").and_then(|v| v.as_str()) {
            Some(id) if is_asset_id(id) => Ok(id.to_owned()),
            _ => Err(Refusal::Server {
                code: UNREADABLE_ANSWER.into(),
            }),
        };
    }
    let code = value
        .pointer("/error/code")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    Err(Refusal::Server {
        code: code.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAP: f64 = MAX_UPLOAD_BYTES as f64;

    #[test]
    fn the_limit_is_the_servers_ten_mebibytes_and_the_words_say_so() {
        assert_eq!(MAX_UPLOAD_BYTES, 10 * 1024 * 1024);
        assert!(Refusal::TooLarge.words().contains("10 MiB"));
        assert_eq!(
            Refusal::Server {
                code: "asset_too_large".into()
            }
            .words(),
            Refusal::TooLarge.words()
        );
    }

    #[test]
    fn a_paste_or_drop_is_one_file_for_one_shape_within_the_limit() {
        assert_eq!(plan(&[], 1), Err(Refusal::NothingGiven));
        assert_eq!(plan(&[Some(5.0), Some(5.0)], 1), Err(Refusal::TooMany));
        assert_eq!(plan(&[Some(5.0)], 0), Err(Refusal::NoTarget));
        assert_eq!(plan(&[Some(5.0)], 2), Err(Refusal::NoTarget));
        assert_eq!(plan(&[Some(0.0)], 1), Err(Refusal::Empty));
        assert_eq!(plan(&[Some(1.0)], 1), Ok(()));
        assert_eq!(plan(&[Some(CAP)], 1), Ok(()));
        assert_eq!(plan(&[Some(CAP + 1.0)], 1), Err(Refusal::TooLarge));
        assert_eq!(plan(&[Some(1e300)], 1), Err(Refusal::TooLarge));
    }

    #[test]
    fn a_size_the_page_does_not_give_or_gives_as_nonsense_is_not_a_reason_to_refuse() {
        // The bytes are counted when they are read, and the server counts them again.
        for claim in [None, Some(f64::NAN), Some(f64::INFINITY), Some(-1.0)] {
            assert_eq!(plan(&[claim], 1), Ok(()), "{claim:?}");
        }
    }

    #[test]
    fn what_was_read_is_counted_and_not_what_the_page_said() {
        assert_eq!(check_read(0), Err(Refusal::Empty));
        assert_eq!(check_read(1), Ok(()));
        assert_eq!(check_read(MAX_UPLOAD_BYTES), Ok(()));
        assert_eq!(check_read(MAX_UPLOAD_BYTES + 1), Err(Refusal::TooLarge));
    }

    #[test]
    fn the_answer_of_the_server_is_an_asset_id_or_a_refusal_with_words() {
        let id = "a".repeat(64);
        assert_eq!(
            of_answer(
                200,
                &format!(r#"{{"ok":true,"id":"{id}","type":"image/png","bytes":3}}"#)
            ),
            Ok(id)
        );
        for body in [
            "",
            "{}",
            r#"{"id":"short"}"#,
            r#"{"id":7}"#,
            &format!(r#"{{"id":"{}"}}"#, "A".repeat(64)),
        ] {
            assert_eq!(
                of_answer(200, body),
                Err(Refusal::Server {
                    code: UNREADABLE_ANSWER.into()
                }),
                "{body}"
            );
        }
        let refused = |status, code: &str| {
            of_answer(
                status,
                &format!(r#"{{"error":{{"code":"{code}","message":"m","retryable":false}}}}"#),
            )
        };
        assert_eq!(
            refused(400, "asset_type_refused"),
            Err(Refusal::Server {
                code: "asset_type_refused".into()
            })
        );
        assert_eq!(
            of_answer(500, "<html>"),
            Err(Refusal::Server {
                code: "unknown".into()
            })
        );
        assert!(
            Refusal::Server {
                code: "asset_type_refused".into()
            }
            .words()
            .contains("SVG")
        );
        assert!(
            Refusal::Server {
                code: "quota_storage".into()
            }
            .words()
            .contains("no room")
        );
    }

    #[test]
    fn a_200_that_is_not_an_uploads_answer_is_told_in_words_and_not_by_the_name_of_its_code() {
        let words = Refusal::Server {
            code: UNREADABLE_ANSWER.into(),
        }
        .words();
        assert_eq!(
            words,
            "The server's answer to the upload could not be read."
        );
        assert!(!words.contains("unreadable_answer") && !words.contains("refused"));
        assert_eq!(
            of_answer(200, "<html>"),
            Err(Refusal::Server {
                code: UNREADABLE_ANSWER.into()
            })
        );
    }

    #[test]
    fn a_code_from_the_server_is_made_safe_and_short_before_it_is_shown() {
        let hostile = format!("evil\u{202e}\u{200b}code{}", "x".repeat(500));
        let words = Refusal::Server { code: hostile }.words();
        assert!(words.chars().count() < 100, "{}", words.len());
        assert!(
            !words
                .chars()
                .any(|c| meldframe_text::is_hidden_text(c) || meldframe_text::is_control_char(c))
        );
        for refusal in [
            Refusal::NothingGiven,
            Refusal::TooMany,
            Refusal::NoTarget,
            Refusal::Empty,
            Refusal::TooLarge,
            Refusal::Unreadable,
            Refusal::NotAnswered,
        ] {
            assert!(refusal.words().ends_with('.'));
        }
    }
}
