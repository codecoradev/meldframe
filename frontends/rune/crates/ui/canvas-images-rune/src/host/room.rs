//! The places of the host: what is held and what is asked for next, who has the room, what is let go.

use super::{ImageHost, MAX_ALIVE, MAX_ALIVE_PIXELS, View};

use std::collections::BTreeSet;

impl ImageHost {
    /// The asset to ask for next: among those that are due and that would have room, the ones on the screen before the others, and
    /// within each the one wanted first. An image seen before is asked for only when it would fit (an image on the screen may take the
    /// place of one that is not); one not seen is asked for when it is on the screen or the limits are not reached.
    pub(super) fn next_to_ask(&self) -> Option<String> {
        let now = self.now.get();
        let view = self.view.borrow();
        let (count, held) = self.totals();
        let free = count < MAX_ALIVE && held < MAX_ALIVE_PIXELS;
        let mut best: Option<((bool, u64), &String)> = None;
        let waiting = self.waiting.borrow();
        for (id, want) in waiting.iter() {
            if want.not_before > now {
                continue;
            }
            let on = view.visible.contains(id);
            let fits = match want.pixels {
                Some(pixels) => self.room_for(&view, pixels, on).is_some(),
                None => on || free,
            };
            let key = (!on, want.seq);
            if fits && best.is_none_or(|(k, _)| key < k) {
                best = Some((key, id));
            }
        }
        best.map(|(_, id)| id.clone())
    }

    /// What the images that are decoded, decoding or still running for an image the scene dropped hold: their number and their pixels.
    pub(super) fn totals(&self) -> (usize, u64) {
        let alive = self.alive.borrow();
        let decoding = self.decoding.borrow();
        let gone = decoding.iter().filter(|d| d.abandoned);
        (
            alive.len() + gone.clone().count(),
            alive.values().sum::<u64>() + gone.map(|d| d.decoded).sum::<u64>(),
        )
    }

    /// Whether an image of `pixels` has room, and what has to be let go for it: nothing when it fits, and, for an image on the screen
    /// (`on`), the decoded images that are off it, the largest first, until it does. `None` when it would not fit even so.
    pub(super) fn room_for(&self, view: &View, pixels: u64, on: bool) -> Option<Vec<String>> {
        let (count, held) = self.totals();
        let fits = |count: usize, held: u64| count < MAX_ALIVE && held + pixels <= MAX_ALIVE_PIXELS;
        if fits(count, held) {
            return Some(Vec::new());
        }
        if !on {
            return None;
        }
        let alive = self.alive.borrow();
        let mut off: Vec<(u64, &String)> = alive
            .iter()
            .filter(|(id, _)| !view.visible.contains(*id) && self.assets.is_ready(id))
            .map(|(id, p)| (*p, id))
            .collect();
        off.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        let (mut count, mut held, mut plan) = (count, held, Vec::new());
        for (p, id) in off {
            if fits(count, held) {
                break;
            }
            count -= 1;
            held -= p;
            plan.push(id.clone());
        }
        fits(count, held).then_some(plan)
    }

    /// Let go of the decoded image of `id` to make room: it is loading again and waits, with its size known, to be asked for.
    pub(super) fn evict(&self, id: &str) {
        let pixels = self.alive.borrow_mut().remove(id);
        if let Some(pixels) = pixels {
            self.assets.evicted(id);
            self.want(id, 0, Some(pixels));
        }
    }

    /// Let go of everything that is not in `named`: the decoded image, the queued bytes, the state of the asset and what waits to be
    /// asked. A decoder at work on one is not stopped (the toolkit cannot be told to): its handle is kept until it ends, and its place,
    /// its pixels and its memory stay counted. A request that is out stays counted until its answer comes, and the answer is dropped.
    pub(super) fn release(&self, named: &BTreeSet<String>) {
        self.assets.keep_only(named);
        self.alive.borrow_mut().retain(|id, _| named.contains(id));
        self.waiting.borrow_mut().retain(|id, _| named.contains(id));
        self.attempts
            .borrow_mut()
            .retain(|id, _| named.contains(id));
        self.queued.borrow_mut().retain(|q| named.contains(&q.id));
        for d in self.decoding.borrow_mut().iter_mut() {
            d.abandoned |= !named.contains(&d.id);
        }
    }
}
