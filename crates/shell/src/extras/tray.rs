//! The pinned tray icons are together with the weather and the clock, unless somebody wants them as an island of their own.
use crate::state::State;
use smooth_core::config::Island;

/// The island of the clock takes them, if there is one.
fn inside(st: &State) -> bool {
    st.cfg.extras.tray_inside && st.cfg.bar.zone(Island::Status).is_some()
}
/// The island the pinned icons are in on a screen.
pub fn home(st: &State, monitor: isize) -> Island {
    if inside(st) && st.islands_on(monitor).any(|i| i == Island::Status) {
        Island::Status
    } else {
        Island::Tray
    }
}
/// The island a panel really grows out of.
pub fn owner(st: &State, i: Island) -> Island {
    if i == Island::Tray && inside(st) {
        Island::Status
    } else {
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_without_the_clock_keeps_the_icons() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        assert_eq!((home(&st, 1), owner(&st, Island::Tray), owner(&st, Island::Pill)), (Island::Status, Island::Status, Island::Pill));
        st.cfg.extras.tray_inside = false;
        assert_eq!((home(&st, 1), owner(&st, Island::Tray)), (Island::Tray, Island::Tray));
        st.cfg.extras.tray_inside = true;
        st.cfg.bar.put(Island::Status, None);
        let there = st.islands_on(1).any(|i| i == Island::Status);
        assert_eq!(home(&st, 1) == Island::Status, there);
    }
}
