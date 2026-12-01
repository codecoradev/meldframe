//! The question before a removal, drawn inline above the collection shown, with Cancel and the answer that goes ahead.
//!
//! It says what will happen, in numbers, and the safe answer, Cancel, takes the focus when it opens (the button that asked sends the focus
//! there with its press, `Tx::focus_when_shown`); a question about another thing takes it again, as the first one did. Escape cancels the question
//! from anywhere inside it and does not close the view around it. Whatever answers it, the focus goes back to the button that asked.
//!
//! The words are `removal_words`; the target and the numbers are the app layer's (`ManageState::removal`), and the question follows the file.

use crate::keys;
use crate::manage_rename::remove_key;
use crate::manage_rename_words::removal_words;
use crate::ui::{Host, Out};
use meldframe_app_model::{Action, ManageOp, Removal};
use meldframe_ui_rune::bound::{self, Colour as C, Theme, colour, space};
use meldframe_ui_rune::controls::{Button, Kit, Size, Variant};
use rune::{El, Key, Mods, Tx, col, row, text};

/// The question about `r`, drawn above the detail of the collection.
pub(crate) fn question<S: 'static>(kit: &Kit, host: &Host<S>, r: &Removal) -> El {
    let theme = if kit.dark { Theme::Dark } else { Theme::Light };
    let words = removal_words(r);
    let back = remove_key(&r.target);
    let act = {
        let (send, back) = (host.send.clone(), back);
        move |s: &mut S, tx: &mut Tx, op: ManageOp| {
            send(s, Out::Action(Action::Manage { op }));
            tx.focus_when_shown(back.clone(), true);
        }
    };
    let cancel = {
        let act = act.clone();
        Button::new("cancel", "Cancel")
            .size(Size::Small)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| act(s, tx, ManageOp::CancelRemove {}))
            .build(kit)
            .key("remove-cancel")
    };
    let confirm = {
        let act = act.clone();
        Button::new("confirm", words.confirm)
            .variant(Variant::Destructive)
            .size(Size::Small)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| act(s, tx, ManageOp::ConfirmRemove {}))
            .build(kit)
            .key("remove-confirm-yes")
    };
    col()
        .key(format!("manage-question@{}", keys::target(&r.target)))
        .role("alertdialog")
        .label("Confirm the removal")
        .description(words.text.clone())
        .w_full()
        .gap(space::S2)
        .px(space::S3)
        .py(space::S2)
        .radius(bound::radius::MD)
        .fill(colour(theme, C::Surface))
        .border(bound::HAIRLINE, colour(theme, C::Border))
        .on_key_preview(move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            let escape = ev.key == Key::Escape && ev.mods == Mods::default();
            if escape {
                act(s, tx, ManageOp::CancelRemove {});
            }
            escape
        })
        .child(
            text(words.text)
                .key("remove-text")
                .font(bound::text_style(
                    bound::font_size::SMALL,
                    bound::font_weight::REGULAR,
                ))
                .color(colour(theme, C::Text))
                .wrap()
                .w_full(),
        )
        .child(row().gap(space::S2).child(cancel).child(confirm))
}
