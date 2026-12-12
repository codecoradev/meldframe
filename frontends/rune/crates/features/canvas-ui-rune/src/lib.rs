//! The canvas of the Rune front end (E8.2.2, E8.3.2): the scene of the app layer drawn as one shape that is rebuilt only when
//! `App::scene_epoch` moves, drawn through the camera of the app layer, with the overlay of the selection and of the gesture
//! that goes on over it, and the pointer, the wheel and the pinch sent to the app layer as actions. The crate keeps no state of
//! the file and decides nothing about a press, a drag or a zoom: what is under a point, what a drag does and where the camera
//! goes is the app layer's (the pointer machine, which asks `App::hit`; `Action::Camera`; T9, E8.1.4).
//!
//! # What is drawn
//!
//! The scene (`paint`, the flat part): the fill of each box with its own alpha and its corner radius, and the border of a box, each at the
//! world rectangle of `meldframe_render::world_rects` (the placement `HitIndex` reads, so the rectangles of the painter and of a
//! click are the same ones; only the rectangles, not the clip or the visibility the hit rule also reads). The opacity of a node
//! is multiplied down the tree, as the web canvas does it (Pixi fades each part alone: a box under a faded frame is as faded as
//! both, and overlapping parts do not fade as one image, `docs/fidelity-contract.md`, row `border`).
//!
//! The camera (`camera`): a transform on the cached scene element (a scale about its top left corner and a shift, with no
//! spring), never a rebuild. A pan, a zoom and a fit change two numbers of an element that shares the shape, so
//! `App::scene_epoch` and `SceneShape::builds` stay where they are. The window's `view` reads `AppState::camera` and
//! `AppState::viewport`; the size of the canvas goes to the app layer as `CameraOp::SetViewport` when the host is laid out.
//!
//! The overlay (`overlay`), in screen points over the scene and not scaled by the zoom: the box of the selection and its handles
//! (`selection`), the outline of the hovered node (`hover`), and what the gesture that goes on shows (`gesture`: the marquee,
//! the nodes that follow the pointer, the insertion line of a drop in a flow, the box of a resize or a draw). Every part is a
//! small element with a key (`selection`, `handle-se`, `hover`, `marquee`, `follow-<id>`, `insertion`, `resize`, `draw`), so
//! the tree dump of the window carries the rectangle of each. Their geometry is the app layer's (`App::selection_rect`,
//! `App::world_rect`, `App::pointer_preview`, `meldframe_app::layout::canvas_overlay`, `meldframe_camera::rect_to_screen`); the
//! overlay is not part of the cached shape and is made again by each view.
//!
//! The pointer (`pointer`) and the camera input (`camera`): a drag of the primary button is `Action::Pointer` with its phases, a
//! move with no button is the hover, a leave abandons the gesture, a wheel or a two-finger scroll is `CameraOp::Wheel` and a pinch
//! (or Ctrl and the wheel) is `CameraOp::ZoomAt`. A drag carries the window's clock (`PointerInput::at_ms`), from which the pointer
//! machine tells a double click, which begins a text edit. Nothing else in the window answers a hit.
//!
//! # Gradients, images, shadows and clip (E8.3.2, second slice)
//!
//! A Rune shape holds flat colours only, so the boxes that have more are elements (`tree`, `rich`): the scene is the flat shape
//! it always was when no box needs one, and otherwise a parent element whose children come in the paint order of the file, a flat
//! shape for each run of plain boxes and an element for each box that needs one. A gradient is Rune's own, at the CSS line
//! of the angle (`El::linear_gradient`, the radial one reaches the farthest corner); an image is `El::pixels_fit` for `cover`
//! and `contain` and `El::pixels` for `fill`, over the fill and the gradient; the shadows of a box are an element behind it, in
//! the model's order, outside the box's own clip; a frame that clips is the parent element of the boxes in it, and only when
//! something in it sticks out (`clip` is on by default, and most frames cut nothing). The border of such a box is a stroke of
//! the flat shape after its element, so the clip never cuts it and it lies over what the box clips. The opacity of a box is
//! multiplied into every colour, as for the flat shape.
//!
//! An image is drawn once the host has settled its asset (`LoadedAssets::ready` or `decoded`); until then, and for a missing or a
//! failed asset, the box draws its fill and gradient, as the web canvas does (`LoadedAssets::problems` lists the codes the shell says
//! once). The scene is built again when an asset changes state, never for a camera change. The host half that loads them is
//! `ImageHost` of the crate `canvas-images-rune` (a shell carries out the fetches it asks for, the toolkit's cache decodes the bytes
//! within limits that crate sets, and a refused, missing or failed image keeps its fill). The host reads the camera and the size of
//! the canvas and gives what is on the screen the places and the requests first, taking the room of what is not when the limits
//! are reached (an image let go that way is loading again, and the scene is built without it); an answer that did not come is
//! asked for again a few times and an image that did not fit when there is room (see that crate's docs).
//!
//! # Text (E8.3.2, third slice)
//!
//! A text node is an element of its own (`rich::text_box`, key `text-<id>`): its words at the box's rectangle in the size and weight
//! of the node and the line height the layout measured with (`meldframe_text_rune::pinned_style`, the one the measurer uses, so the
//! lines are as tall as the box was sized for), wrapped at the width of the box when it has one, aligned by `textAlign`, in the node's
//! fill with the opacity multiplied in (no fill is black, as on the web canvas). It is placed and clipped like any other box: the camera
//! scales it (the toolkit rasterizes a scaled text at its resting size, so it stays sharp), a frame above that clips cuts it, and a pan
//! rebuilds nothing. A text that would be under 3 pixels high at the zoom is not an element (`lod`: Rune lays out and shapes each text
//! element on every frame, and nobody reads a text of 2 pixels); the zoom is read in quarter octaves and the scene is built again only
//! where the zoom crosses a font size the scene holds, so a zoom between two sizes rebuilds nothing either. A size under a pixel is
//! measured and drawn at that size (the model refuses one), and a size that is not a positive number has no text. The model has one family (the bundled Inter) and no letter spacing or line height, so those are not
//! drawn. Control characters other than the line break and the tab are left out and the words are cut at 20,000 characters
//! (`drawn_text`); a bidirectional override or a zero-width character is the node's content and is drawn, and it reorders or hides
//! only within that one element. A glyph the bundled font does not have (Hebrew, CJK) is drawn from a system font when the host has
//! them and as a missing glyph when it has not, which is the machine-dependent fallback of `docs/fidelity-contract.md`. The words are
//! hidden from the accessibility tree: they are drawn content, a file holds thousands, and the Layers panel is the accessible list
//! of the nodes.
//!
//! # What is not drawn, and what is not done
//!
//! A shadow is not cut out of the inside of its own box (the web canvas draws the box over it with a cut), so a box with a
//! translucent fill, no fill or an opacity below 1 shows its shadow through; and an ellipse that is not a circle is a pill,
//! as on the web canvas. The border of a box with no element of its own is drawn right after its fill, so its children cover
//! it (the web canvas draws it over them). A text is drawn from its box's top left corner by the toolkit's own line box, so a node whose
//! text is taller than its box shows below it and is not cut, as on the web canvas. An image is decoded to at most 2,048 pixels on
//! its longest side, so a large photograph zoomed in past that shows the decoded pixels; an animation shows its first frame; an SVG,
//! AVIF, BMP or ICO is refused (the server stores none of them). An image that is refused for what it is (not an image, too big,
//! cut short, not decodable), an asset the server does not have and an answer that is too long are final until the file is loaded
//! again; one whose answer did not come is asked for again after 2, 8 and 30 seconds, and one that did not fit the limits when
//! there is room. A text under 3 pixels high at the zoom is not drawn, where the web canvas draws a smudge. Guides: the app layer exposes no guide (neither a snap line nor a distance), so none is drawn; that is a gap
//! of the app layer and not of this crate. The touch rings of the Activity panel (`AppState::activity.touches`) are not drawn
//! yet: the data is exposed, the colours of an actor's tone and the ring's geometry are not bound to the Rune tokens. Space held
//! for a pan, and a pointer that is not the primary button, are not sent: the window has no key state for them yet.

mod camera;
mod gesture;
mod hover;
mod lod;
mod look;
mod overlay;
mod paint;
mod pointer;
mod rich;
mod scene;
mod selection;
mod tree;

use meldframe_app::{Action, App};
use meldframe_ui_rune::THEME;
use meldframe_ui_rune::bound::Theme;
use rune::{El, Tx, el};
use std::rc::Rc;

pub use camera::{magnify, modifiers, place, viewport, wheel};
pub use canvas_images_rune::{AssetState, Assets, LoadedAssets, NoAssets};
pub use overlay::{overlay, overlay_themed};
pub use paint::paint;
pub use pointer::{Space, click, drag, hover, leave, now_ms};
pub use scene::SceneShape;

/// The canvas element: the held shape on the page colour, drawn through the camera of the app, with the overlay over it. `send`
/// is called with the actions of what the person did on it (the points are in points from the top left corner of the canvas):
/// the phases of a drag, the move of the hover, a leave, the wheel, the pinch, and the size of the canvas once it has one. It
/// takes the room the shell's column leaves.
pub fn view<S: 'static>(
    app: &App,
    shape: &SceneShape,
    send: impl Fn(&mut S, Vec<Action>) + 'static,
) -> El {
    view_with(app, shape, send, None)
}

/// [`view`] with `over`, an element the shell lays over the scene and the overlay inside the canvas (the field of a text edit,
/// `text-edit-ui-rune`): it is a child of the canvas, so it is placed in the canvas's own points, and a press on it is its own.
pub fn view_with<S: 'static>(
    app: &App,
    shape: &SceneShape,
    send: impl Fn(&mut S, Vec<Action>) + 'static,
    over: Option<El>,
) -> El {
    view_themed(app, shape, send, over, THEME)
}

/// [`view_with`] in the colours of `theme`'s table: the page behind the scene and the overlay (the selection, the hover and the
/// gesture). The scene is the file's own colours and does not follow the theme. `space` is the shell's Space flag: the shell writes
/// it (`Space::set`, from its key handler) and the pointer actions stamp it onto `PointerInput::space` each event, so a press while
/// Space is held pans. A `Space::default()` (the flag off) is for a host with no key handler.
pub fn view_themed<S: 'static>(
    app: &App,
    shape: &SceneShape,
    send: impl Fn(&mut S, Vec<Action>) + 'static,
    over: Option<El>,
    theme: Theme,
) -> El {
    view_themed_with_space(app, shape, send, over, theme, pointer::Space::default())
}

/// [`view_themed`] with the shell's Space flag.
pub fn view_themed_with_space<S: 'static>(
    app: &App,
    shape: &SceneShape,
    send: impl Fn(&mut S, Vec<Action>) + 'static,
    over: Option<El>,
    theme: Theme,
    space: pointer::Space,
) -> El {
    let (to, held) = (Rc::new(send), |tx: &Tx| tx.mods());
    let (drag_to, move_to, leave_to, wheel_to, pinch_to, size_to) = (
        to.clone(),
        to.clone(),
        to.clone(),
        to.clone(),
        to.clone(),
        to.clone(),
    );
    let drag_space = space.clone();
    let host = el()
        .key("canvas-host")
        .label("Canvas")
        .fill(look::page(theme))
        .grow(1.0)
        .w_full()
        .clip_soft(0.0)
        // What the camera and the overlay change lands on the frame: a marquee that fades out after the release, or a world that
        // springs to a new zoom, would be drawn where the app layer says nothing is.
        .instant_changes()
        .on_layout(move |s: &mut S, [_, _, w, h]| size_to(s, vec![viewport(w, h)]))
        .pointer_buttons([rune::PointerButton::Middle])
        .on_drag(move |s: &mut S, d: &mut rune::Drag, tx: &mut Tx| {
            let middle = tx.button() == rune::PointerButton::Middle;
            drag_to(
                s,
                vec![pointer::drag(d, held(tx), now_ms(tx), &drag_space, middle)],
            )
        })
        .on_pointer_move_local(move |s: &mut S, e, tx: &mut Tx| {
            // A move with a button down is a phase of the drag, which `on_drag` sends.
            if !e.pressing {
                move_to(s, vec![pointer::hover(e.x, e.y, held(tx), &space)]);
            }
        })
        .on_hover_change(move |s: &mut S, over, _: &mut Tx| {
            if !over {
                leave_to(s, vec![leave()]);
            }
        })
        .on_wheel(move |s: &mut S, e, _: &mut Tx| {
            wheel_to(s, vec![wheel(&e)]);
            true
        })
        .on_magnify(move |s: &mut S, e, _: &mut Tx| {
            pinch_to(s, magnify(&e).into_iter().collect());
            true
        })
        .child(place(shape.element(app), &app.state().camera));
    let host = match overlay_themed(app, theme) {
        Some(parts) => host.child(parts),
        None => host,
    };
    match over {
        Some(over) => host.child(over),
        None => host,
    }
}
