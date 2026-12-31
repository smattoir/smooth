//! The wave of the dock on this bar: how far icons may grow, who makes room, and where the pointer still counts as over them.
//! The formulas are in `smooth_compose::swell`. This is a part of `overlay`, so that the original keeps its own file.
use super::*;
use smooth_compose::swell::Bed;
use smooth_core::config::Bar;
use views::bar::{H, SLOT};

/// How far from the pointer icons still grow: three places, or a little more than two where nothing makes room.
const REACH: f32 = 3.0 * SLOT;
const SHORT: f32 = 92.0;
/// An icon this high ends well inside the window of the bar.
const TALLEST: f32 = 66.0;

/// Titles, the button for more apps and an upright bar need every place where it is.
pub fn waves(st: &State, ctx: Ctx) -> bool {
    let bar = &st.cfg.bar;
    st.cfg.extras.wave && bar.magnify && !bar.edge.upright() && views::bar::titles(st, ctx).0 == 0.0 && st.tasks_on(ctx.monitor).len() <= ctx.apps
}
/// How far an icon grows in the wave.
fn grows(bar: &Bar) -> f32 {
    bar.growth.min(TALLEST / bar.icon_size).max(1.0)
}
/// How far the largest icon stands out of its island.
pub fn over(st: &State, ctx: Ctx) -> f32 {
    let bar = &st.cfg.bar;
    let icon = bar.icon_size * if waves(st, ctx) { grows(bar) } else { bar.grows() };
    (icon + (H - bar.icon_size) / 2.0 - H).max(0.0)
}
/// How far above the bar something opens that belongs to an icon, clear of the largest one.
pub fn clear(st: &State, ctx: Ctx, usual: f32) -> f32 {
    if waves(st, ctx) {
        usual.max(over(st, ctx) + 7.0)
    } else {
        usual
    }
}
/// For each island where it is moored: before or after the icons, and how much more than the usual gap lies between. And how
/// far the wave may push both ways until the first or the last one would leave the screen.
fn moorings(places: &[(Island, Rect)], apps: Rect, width: f32, margin: f32) -> (Vec<(Island, f32, f32)>, f32) {
    let (mut out, mut free) = (vec![(Island::Apps, 0.0, 0.0)], f32::MAX);
    for way in [-1.0, 1.0] {
        // From the icons outwards.
        let mut row: Vec<_> = places.iter().filter(|p| p.0 != Island::Apps && (p.1.cx() - apps.cx()) * way > 0.0).collect();
        row.sort_by(|a, b| (a.1.cx() * way).total_cmp(&(b.1.cx() * way)));
        let ends = |r: Rect| if way < 0.0 { (-r.right(), -r.x) } else { (r.x, r.right()) };
        let (mut at, mut room) = (ends(apps).1, 0.0);
        for (i, r) in row {
            let (near, far) = ends(*r);
            room += (near - at - layout::GAP).max(0.0);
            at = far;
            out.push((*i, way, room));
        }
        let wall = if way < 0.0 { -margin } else { width - margin };
        free = free.min(room + (wall - at).max(0.0));
    }
    (out, free)
}

impl Overlay {
    /// Tell the wave how things are around the icons now.
    pub(super) fn swell(&mut self, st: &State, motion: Motion) -> Result<()> {
        let Some((what, r)) = self.bar.iter().find(|b| b.0 == Island::Apps).map(|b| (&b.1.what, b.1.rect)) else { return Ok(()) };
        let (bar, k) = (&st.cfg.bar, self.scale);
        let places: Vec<_> = self.bar.iter().map(|b| (b.0, b.1.rect)).collect();
        let (moored, free) = moorings(&places, r, self.ctx.w, bar.distance.min(layout::GAP));
        for (i, way, room) in moored {
            if let Some(b) = self.carriers.iter().find(|c| c.0 == i).and_then(|c| c.1.berth.as_ref()) {
                b.moor(way, (room * k).round())?;
            }
        }
        let on = bar.magnify && !motion.reduced && matches!(what, What::Island(_));
        let wave = on && waves(st, self.ctx) && self.bar.iter().all(|b| matches!(b.1.what, What::Island(_)));
        // Half of what the reach times the growth comes to goes to each side.
        let spread = if wave { (grows(bar) - 1.0).min(2.0 * free / REACH) } else { 0.0 };
        let least = bar.grows().min(bar.growth) - 1.0;
        let bed = Bed { at: r.x * k, len: r.w * k, reach: if wave { REACH } else { SHORT } * k, grow: if on { spread.max(least) } else { 0.0 }, spread };
        self.lens.bed(bed, motion.follow())
    }
    /// The icons stand out of their island while the pointer is there, and that is over them too.
    fn risen(&self, st: &State) -> Option<Rect> {
        let s = self.surface(Slot::Bar(Island::Apps)).filter(|s| self.lens.over() && self.lens.waves() && matches!(s.what, What::Island(_)) && self.side.shows(Island::Apps))?;
        let seat = self.seat(s.rect);
        Some(self.edge.place((self.ctx.w, self.ctx.h), Seat { deep: seat.deep + over(st, self.ctx) + 2.0, ..seat }))
    }
    pub(super) fn risen_mask(&self, st: &State) -> Option<(i32, i32, i32, i32, i32)> {
        let r = px(self.risen(st)?, self.scale);
        Some((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0))
    }
    /// That point as one in the middle of the island.
    pub(super) fn risen_hit(&self, st: &State, i: Island, x: f32, y: f32) -> Option<(f32, f32)> {
        let r = self.risen(st).filter(|r| i == Island::Apps && r.contains(x, y))?;
        let s = self.surface(Slot::Bar(i))?;
        Some((x - r.x, s.rect.h / 2.0))
    }
    /// The icon previews belong to, where they come from and go back to.
    pub(super) fn drop_of(st: &State, w: &What, bar: &[(Island, Surface)], scale: f32) -> Option<Shape> {
        let What::Windows(id) = w else { return None };
        let s = &bar.iter().find(|b| b.0 == Island::Apps).filter(|_| st.cfg.extras.drops)?.1;
        let r = s.page.out.sprites.iter().find(|p| p.key == *id)?.r.offset(s.rect.x, s.rect.y);
        Some(Shape { rect: px(r, scale), radius: 9.0 * scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_between_islands_is_used_up_before_anybody_moves() {
        let at = |x: f32, w: f32| rect(x, 1000.0, w, 40.0);
        // 20 free before the icons, then a neighbour, and 100 to the last one.
        let places = [(Island::Pill, at(472.0, 100.0)), (Island::Apps, at(600.0, 400.0)), (Island::Ai, at(1008.0, 40.0)), (Island::Status, at(1156.0, 200.0))];
        let (m, free) = moorings(&places, places[1].1, 1920.0, 8.0);
        let of = |i: Island| m.iter().find(|x| x.0 == i).map(|x| (x.1, x.2)).unwrap();
        assert_eq!((of(Island::Pill), of(Island::Apps)), ((-1.0, 20.0), (0.0, 0.0)));
        assert_eq!((of(Island::Ai), of(Island::Status)), ((1.0, 0.0), (1.0, 100.0)));
        assert_eq!(free, 484.0);
        // A full bar has nothing to give.
        let full = [(Island::Pill, at(8.0, 584.0)), (Island::Apps, at(600.0, 400.0)), (Island::Status, at(1008.0, 904.0))];
        assert_eq!(moorings(&full, full[1].1, 1920.0, 8.0).1, 0.0);
    }
}
