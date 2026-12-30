//! The page of the settings about what this fork adds. It is a part of `views::settings`, whose rows it is made of.
use super::*;
use crate::extras::{convert, walls, Do, Extra};
use smooth_core::extras::Daily;
use smooth_extras::emoji;
use smooth_extras::lang::xt;

pub fn name() -> (char, &'static str) {
    ('\u{EA86}', xt("Extras"))
}
/// What starts over with this page.
pub const KEYS: &[&str] = &["extras.look", "extras.look_plays", "extras.emoji", "extras.emoji_key", "extras.emoji_tone", "extras.notes", "extras.daily", "extras.drift", "extras.fade"];

pub fn rows(l: &mut List) {
    let x = &l.ui.st.cfg.extras;
    l.section(xt("Files"));
    l.toggle(xt("Space shows the chosen file"), xt("In Explorer and on the desktop, without opening a program"), x.look, |c| c.extras.look ^= true);
    if x.look {
        l.toggle(xt("Play videos and music at once"), "", x.look_plays, |c| c.extras.look_plays ^= true);
    }
    l.button(xt("Convert files"), xt("Pictures, sounds, films, PDF and Office files"), xt("Choose"), Act::Extra(Do::Convert(convert::Step::Open)));
    l.section(xt("Emojis"));
    l.toggle(xt("Emojis next to what was copied"), xt("The last page of what Win + V opens"), x.emoji, |c| c.extras.emoji ^= true);
    if x.emoji {
        l.toggle(xt("Win + . opens them too"), xt("In the place of the emojis of Windows"), x.emoji_key, |c| c.extras.emoji_key ^= true);
        let hand = emoji::which("✋").map(|i| &emoji::all()[i]);
        let tones: Vec<_> = (0..6u8)
            .map(|tone| {
                let set = Act::Set(Rc::new(move |c: &mut Config| c.extras.emoji_tone = tone));
                (hand.map_or(String::new(), |h| h.with(tone)), x.emoji_tone == tone, set)
            })
            .collect();
        l.choose(xt("Skin colour"), "", &tones);
    }
    l.section(xt("Notes"));
    l.toggle(xt("Notes in the home panel"), xt("They stay on this computer"), x.notes, |c| c.extras.notes ^= true);
    l.section(xt("Wallpaper"));
    let every = if x.daily == Daily::Off { String::new() } else { format!("{}: {}", xt("A new one every day"), walls::name(x.daily)) };
    l.button(xt("Wallpapers from the internet"), if every.is_empty() { xt("From Bing, Unsplash and Wallhaven") } else { &every }, xt("Choose"), Act::Open(What::Extra(Extra::Walls)));
    l.section(xt("OLED screens"));
    l.toggle(xt("Move the bar a little"), xt("By a pixel every two minutes, so that nothing burns in"), x.drift, |c| c.extras.drift ^= true);
    let min = |n: u32| format!("{n} {}", xt("min"));
    l.pick(xt("Fade the bar"), xt("While nobody touches the mouse or the keyboard"), picks!(x.fade, extras.fade; xt("Never") => 0, &min(1) => 1, &min(5) => 5, &min(15) => 15));
}
