//! The wave of the dock on this bar: how far icons may grow, who makes room, and where the pointer still counts as over them.
//! The formulas are in `smooth_compose::swell`. This is a part of `overlay`, so that the original keeps its own file.
use super::*;
use smooth_compose::swell::Bed;
use smooth_compose::water::{Berth, DropGlass, Moored, Pool, Side, MERGED};
use smooth_core::config::Bar;
use views::bar::{H, SLOT};
use windows::UI::Composition::ContainerVisual;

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
/// How much of the gap between two islands closes before one pushes the other.
const CLOSES: f32 = layout::GAP - MERGED;
/// By which part of its length a side may get narrower once it has reached the edge of the screen.
const YIELDS: f32 = 0.12;

/// For each island where it is moored: before or after the icons, and how far those may grow until it moves. How things are on both
/// sides, and how far the wave may push there.
fn moorings(places: &[(Island, Rect)], apps: Rect, width: f32, margin: f32, closes: f32) -> (Vec<(Island, f32, f32)>, [Side; 2], f32) {
    let (mut out, mut sides, mut free) = (vec![(Island::Apps, 0.0, 0.0)], [Side::default(); 2], f32::MAX);
    for (side, way) in sides.iter_mut().zip([-1.0, 1.0]) {
        // From the icons outwards.
        let mut row: Vec<_> = places.iter().filter(|p| p.0 != Island::Apps && (p.1.cx() - apps.cx()) * way > 0.0).collect();
        row.sort_by(|a, b| (a.1.cx() * way).total_cmp(&(b.1.cx() * way)));
        let ends = |r: Rect| if way < 0.0 { (-r.right(), -r.x) } else { (r.x, r.right()) };
        let (mut at, mut room) = (ends(apps).1, 0.0);
        let wall = if way < 0.0 { -margin } else { width - margin };
        for (i, r) in row {
            let (near, far) = ends(*r);
            room += (near - at - layout::GAP).max(0.0) + closes;
            at = far;
            out.push((*i, way, room));
            if !side.any {
                *side = Side { at: near * way, first: room, wall: wall * way, any: true, all: 0.0 };
            }
        }
        side.all = room + (wall - at).max(0.0);
        free = free.min(side.all + if side.any { YIELDS * (side.wall - side.at).abs() } else { 0.0 });
    }
    (out, sides, free)
}

/// The water between the islands, and what the pointer does to it.
#[derive(Default)]
pub struct Water {
    /// It is there at all, and since the last look at things.
    on: bool,
    pool: Option<(Row, Pool)>,
    over: Option<Island>,
    pointer: Option<(f32, f32)>,
}
#[derive(PartialEq)]
struct Row {
    islands: Vec<(ContainerVisual, f32, f32, bool)>,
    screen: (f32, f32),
    scale: f32,
    up: f32,
}
impl Water {
    pub(super) fn point(&mut self, at: Option<(f32, f32)>) {
        self.pointer = at;
        if let Some((_, pool)) = &self.pool {
            let _ = pool.pointer(at);
        }
    }
    pub(super) fn reset(&mut self) {
        self.pool = None;
    }
}

impl Overlay {
    /// Tell the wave how things are around the icons now.
    pub(super) fn swell(&mut self, st: &State, motion: Motion, held: Option<Island>) -> Result<()> {
        let (bar, k) = (&st.cfg.bar, self.scale);
        self.water.on = held.is_none() && st.pal.edge.is_none() && st.cfg.extras.wave && !motion.reduced && !bar.edge.upright() && !self.whole(st);
        if let Some((what, r)) = self.bar.iter().find(|b| b.0 == Island::Apps).map(|b| (&b.1.what, b.1.rect)) {
            let places: Vec<_> = self.bar.iter().map(|b| (b.0, b.1.rect)).collect();
            let on = bar.magnify && !motion.reduced && matches!(what, What::Island(_));
            let wave = on && waves(st, self.ctx) && self.bar.iter().all(|b| matches!(b.1.what, What::Island(_)));
            let (moored, sides, free) = moorings(&places, r, self.ctx.w, bar.distance.min(layout::GAP), if self.water.on { CLOSES } else { 0.0 });
            for (i, way, room) in moored {
                let Some(at) = places.iter().find(|p| p.0 == i).map(|p| px(p.1, k)) else { continue };
                if let Some(b) = self.berth(i) {
                    b.moor(Moored { way, room: room * k, left: at.x, right: at.right(), middle: at.cy() })?;
                }
            }
            self.lens.banks(sides.map(|s| Side { at: s.at * k, first: s.first * k, all: s.all * k, wall: s.wall * k, ..s }))?;
            // Half of what the reach times the growth comes to goes to each side.
            let spread = if wave { (grows(bar) - 1.0).min(2.0 * free / REACH) } else { 0.0 };
            let least = bar.grows().min(bar.growth) - 1.0;
            let bed = Bed { at: r.x * k, len: r.w * k, reach: if wave { REACH } else { SHORT } * k, grow: if on { spread.max(least) } else { 0.0 }, spread };
            self.lens.bed(bed, motion.follow())?;
        }
        self.pour(st)?;
        self.ripple(motion)
    }
    fn berth(&self, i: Island) -> Option<&Berth> {
        self.carriers.iter().find(|c| c.0 == i)?.1.berth.as_ref()
    }
    /// The islands from left to right that are nothing but islands now.
    fn row(&self) -> Vec<(Island, Rect)> {
        let mut row: Vec<_> = self.bar.iter().filter(|b| matches!(b.1.what, What::Island(_)) && self.side.shows(b.0)).map(|b| (b.0, b.1.rect)).collect();
        row.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        row
    }
    fn close(a: Rect, b: Rect) -> bool {
        (b.x - a.right() - layout::GAP).abs() < 1.5
    }
    /// The glass is shared behind the content. Panels, tall notifications
    /// and islands being dragged retain their independent glass.
    pub(super) fn pour(&mut self, st: &State) -> Result<()> {
        let k = self.scale;
        let row: Vec<_> = if self.water.on { self.row().into_iter().filter(|(_, r)| r.h <= views::bar::PILL_H).collect() } else { vec![] };
        let drops: Vec<_> = row
            .iter()
            .filter_map(|(i, _)| {
                let glass = &self.bar.iter().find(|b| b.0 == *i)?.1.glass;
                let carrier = &self.carriers.iter().find(|c| c.0 == *i)?.1;
                Some(DropGlass { glass, carrier, apps: *i == Island::Apps && self.lens.waves() })
            })
            .collect();
        if !row.windows(2).any(|w| Self::close(w[0].1, w[1].1)) && !drops.iter().any(|d| d.apps) {
            self.water.reset();
            return Ok(());
        }
        let key = Row {
            islands: drops
                .iter()
                .map(|d| {
                    let r = d.glass.target().rect;
                    (d.glass.root.clone(), r.y, r.h, d.apps)
                })
                .collect(),
            screen: self.whole_screen(),
            scale: k,
            up: self.edge.inward(1.0).1,
        };
        if self.water.pool.as_ref().is_some_and(|(current, _)| current == &key) {
            return Ok(());
        }
        // Release the old row before the next one takes ownership of its shadows.
        self.water.reset();
        let pool = Pool::new(&self.gfx, &drops, &self.lens, &self.style, &st.pal, key.up, k);
        // Keep the ordinary islands usable if the compositor lacks visual surfaces.
        if let Ok(mut pool) = pool {
            pool.attach(&self.bars)?;
            pool.pointer(self.water.pointer)?;
            self.water.pool = Some((key, pool));
        }
        Ok(())
    }
    /// The pointer is over that island now, or no longer. Says whether water has an answer to that.
    pub(super) fn wade(&mut self, i: Island, on: bool, motion: Motion) -> bool {
        self.water.over = if on { Some(i) } else { self.water.over.filter(|o| *o != i) };
        self.water.on && self.ripple(motion).is_ok()
    }
    /// The island under the pointer swells a little, and those next to it come closer until they touch.
    fn ripple(&self, motion: Motion) -> Result<()> {
        let (row, k) = (self.row(), self.scale);
        let at = self.water.over.filter(|i| self.water.on && !(*i == Island::Apps && self.lens.waves())).and_then(|i| row.iter().position(|r| r.0 == i));
        let mut moves = vec![(0.0, 0.0); row.len()];
        if let Some(n) = at {
            let swell = if row[n].0 == Island::Apps { 0.0 } else { (6.0 / row[n].1.w).min(0.06) };
            moves[n].1 = swell;
            let near = CLOSES - swell * row[n].1.w / 2.0;
            let (mut by, mut m) = (near, n);
            while m > 0 && Self::close(row[m - 1].1, row[m].1) {
                m -= 1;
                moves[m].0 = by;
                by *= 0.35;
            }
            (by, m) = (-near, n);
            while m + 1 < row.len() && Self::close(row[m].1, row[m + 1].1) {
                m += 1;
                moves[m].0 = by;
                by *= 0.35;
            }
        }
        for ((i, _), (aside, swell)) in row.iter().zip(moves) {
            if let Some(b) = self.berth(*i) {
                b.swim(aside * k, swell, motion.bounce())?;
            }
        }
        Ok(())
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
    fn leaving_the_bar_releases_the_last_island_without_another_enter() -> Result<()> {
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED)?;
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
        };
        win::register()?;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.cfg.extras.wave = true;
        st.cfg.bar.backing = Backing::Off;
        st.cfg.bar.left.clear();
        st.cfg.bar.right.clear();
        st.cfg.bar.order = vec![Island::Cpu, Island::Pill, Island::Apps];
        let monitor = Monitor { id: 1, name: String::new(), x: 0, y: 0, w: 1280, h: 220, scale: 1.0, primary: true };
        // Keep both native windows hidden while exercising the real hover path.
        let mut screen = Overlay::new(&Gfx::new()?, &st, &monitor, true, true)?;
        screen.side = crate::overlay::Side::Here;
        let motion = Motion::default();
        screen.refresh(&st, motion, &Shown::default(), u32::MAX)?;
        assert!(screen.water.on && screen.water.pool.is_some());
        for i in [Island::Pill, Island::Cpu, Island::Apps] {
            assert!(screen.berth(i).is_some());
            screen.point_liquid(Some(screen.island(i).unwrap().center_point()));
            screen.lift(i, true, motion);
            assert_eq!(screen.water.over, Some(i));
            screen.point_liquid(None);
            screen.lift(i, false, motion);
            assert_eq!(screen.water.over, None);
        }
        // A drag temporarily disables the effect. Rebuilding the row must not revive it.
        screen.lift(Island::Pill, true, motion);
        screen.swell(&st, motion, Some(Island::Pill))?;
        screen.lift(Island::Pill, false, motion);
        screen.swell(&st, motion, None)?;
        assert!(screen.water.on && screen.water.over.is_none());
        Ok(())
    }

    #[test]
    fn room_between_islands_is_used_up_before_anybody_moves() {
        let at = |x: f32, w: f32| rect(x, 1000.0, w, 40.0);
        // 20 free before the icons, then a neighbour, and 100 to the last one.
        let places = [(Island::Pill, at(472.0, 100.0)), (Island::Apps, at(600.0, 400.0)), (Island::Ai, at(1008.0, 40.0)), (Island::Status, at(1156.0, 200.0))];
        let (m, sides, free) = moorings(&places, places[1].1, 1920.0, 8.0, 6.0);
        let of = |i: Island| m.iter().find(|x| x.0 == i).map(|x| (x.1, x.2)).unwrap();
        assert_eq!((of(Island::Pill), of(Island::Apps)), ((-1.0, 26.0), (0.0, 0.0)));
        assert_eq!((of(Island::Ai), of(Island::Status)), ((1.0, 6.0), (1.0, 112.0)));
        assert_eq!(sides[0], Side { at: 572.0, first: 26.0, all: 490.0, wall: 8.0, any: true });
        assert_eq!((sides[1].at, sides[1].all, sides[1].wall), (1008.0, 668.0, 1912.0));
        assert!((free - (490.0 + 0.12 * 564.0)).abs() < 0.01);
        // A full bar still gives way: its gaps close, and both sides get narrower.
        let full = [(Island::Pill, at(8.0, 584.0)), (Island::Apps, at(600.0, 400.0)), (Island::Status, at(1008.0, 904.0))];
        assert!(moorings(&full, full[1].1, 1920.0, 8.0, 6.0).2 > 63.0);
    }
}
