//! The page of the settings about what this fork adds. It is a part of `views::settings`, whose rows it is made of.
use super::*;
use crate::extras::{convert, downloads, sound, themes, walls, Bar as ExtraBar, Do, Extra};
use smooth_core::extras::{Bars, Corners, Daily, Outline};
use smooth_extras::emoji;
use smooth_extras::lang::xt;

pub fn name() -> (char, &'static str) {
    ('\u{EA86}', xt("Extras"))
}
/// Shortcut at the top of Settings -> Appearance.
pub fn look_shortcut(l: &mut List) {
    l.button(xt("Themes and windows"), xt("Liquid Glass, full themes and mouse pointers"), xt("Choose"), Act::Open(What::Extra(Extra::Themes)));
}
/// Automatic updates switch also shown in Settings -> About.
pub fn auto_update_row(l: &mut List) {
    let on = l.ui.st.cfg.extras.auto_update;
    l.toggle(xt("Automatic updates"), xt("Installs new fork versions in the background"), on, |c| c.extras.auto_update ^= true);
}
/// Shown with the other shortcuts.
pub fn back_row(l: &mut List) {
    let on = l.ui.st.cfg.extras.back_key;
    l.toggle("Alt+Z", xt("Brings the settings back where you left them, up to two minutes after they closed"), on, |c| c.extras.back_key ^= true);
}
/// Shown with the other settings of the tray.
pub fn tray_row(l: &mut List) {
    let on = l.ui.st.cfg.extras.tray_inside;
    l.toggle(xt("Tray icons next to the weather and the clock"), "", on, |c| c.extras.tray_inside ^= true);
}
/// What starts over with this page.
pub const KEYS: &[&str] = &[
    "extras.material",
    "extras.outline",
    "extras.blend",
    "extras.second",
    "extras.bars",
    "extras.corners",
    "extras.sheer",
    "extras.glass_all",
    "extras.glass_shine",
    "extras.glass_vivid",
    "extras.line_width",
    "extras.liquid_tint",
    "extras.liquid_tint_strength",
    "extras.liquid_refract",
    "extras.glow",
    "extras.glow_strength",
    "extras.deep_glass",
    "extras.private_audio",
    "extras.board_volume",
    "extras.board_monitor",
    "extras.board_device",
    "extras.board_monitor_device",
    "extras.board_bar",
    "extras.board_keys",
    "extras.back_key",
    "extras.tray_inside",
    "extras.level_card",
    "extras.browser_sound",
    "extras.auto_update",
    "extras.notes_online",
    "extras.follow",
    "extras.look",
    "extras.look_plays",
    "extras.emoji",
    "extras.emoji_key",
    "extras.emoji_tone",
    "extras.notes",
    "extras.daily",
    "extras.daily_words",
    "extras.convert_menu",
    "extras.drift",
    "extras.fade",
    "extras.wave",
    "extras.drops",
];

pub fn rows(l: &mut List) {
    let cfg = &l.ui.st.cfg;
    let x = &cfg.extras;
    let fr = smooth_core::i18n::language_code() == "fr";
    l.section(if fr { "Pour commencer" } else { "Get started" });
    l.note(if fr { "Choisissez une activité. Les réglages détaillés restent disponibles plus bas." } else { "Choose what you want to do. Detailed settings are below." });
    l.button(
        if fr { "Essayer un thème" } else { "Try a theme" },
        if fr { "Prévisualiser, puis appliquer ou annuler" } else { "Preview, then apply or cancel" },
        xt("Choose"),
        Act::Open(What::Extra(Extra::Themes)),
    );
    l.button(
        if fr { "Créer une scène" } else { "Create a scene" },
        if fr { "Enregistrer le fond, les couleurs et les effets" } else { "Save the wallpaper, colors and effects" },
        xt("Choose"),
        Act::Open(What::Extra(Extra::Scenes)),
    );
    l.button(
        if fr { "Découvrir la soundboard" } else { "Explore the soundboard" },
        if fr { "Ajouter un son, puis l'écouter localement" } else { "Add a sound, then listen locally" },
        xt("Choose"),
        Act::Extra(Do::Sound(sound::Step::Guide(false))),
    );
    l.button(
        if fr { "Configurer la sortie micro" } else { "Set up microphone output" },
        if fr { "Choisir la sortie dans la soundboard, puis le micro dans l'appel" } else { "Choose the soundboard output, then the mic in your call" },
        xt("Choose"),
        Act::Extra(Do::Sound(sound::Step::Guide(true))),
    );
    l.section(if fr { "Réglages avancés" } else { "Advanced settings" });
    l.section(xt("Bar"));
    let dock = x.dock(cfg);
    l.switch(xt("Icons like in a dock"), xt("They grow under the pointer, and their neighbours make room"), dock, Act::Set(Rc::new(move |c| smooth_core::extras::set_dock(c, !dock))));
    if cfg.bar.magnify && !dock {
        l.toggle(xt("Neighbours make room for icons that grow"), "", x.wave, |c| c.extras.wave ^= true);
    }
    l.toggle(xt("Previews come out of their icon"), "", x.drops, |c| c.extras.drops ^= true);
    l.toggle(xt("Show the volume on a card above the bar"), "", x.level_card, |c| c.extras.level_card ^= true);
    let glass = cfg.bar.start_button == StartButton::Search;
    l.switch(
        xt("Magnifying glass instead of Start"),
        xt("Replaces the Start icon; you can also choose under Start and search"),
        glass,
        Act::Set(Rc::new(move |c| c.bar.start_button = if glass { StartButton::Smooth } else { StartButton::Search })),
    );
    l.section(xt("Windows of all programs"));
    let hint = match smooth_core::i18n::language_code() {
        "fr" => "Essayez un style sur le bureau avant de l’appliquer",
        "en" => "Try a style on your desktop before applying it",
        _ => xt("One click changes everything, another one undoes it"),
    };
    l.button(xt("Themes"), hint, xt("Choose"), Act::Open(What::Extra(Extra::Themes)));
    l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Like Windows") => Theme::Auto, tr("Dark") => Theme::Dark, tr("Light") => Theme::Light));
    let bar_clear = ((0.95 - cfg.look.tint) / 0.65).clamp(0.0, 1.0);
    l.amount(xt("Bar transparency"), &percent((bar_clear * 100.0).round()), bar_clear, Slide::Extra(ExtraBar::Clearness));
    l.pick(
        xt("Line around the window in front"),
        "",
        picks!(x.outline, extras.outline; xt("None") => Outline::Off, xt("Thin") => Outline::Thin, xt("Thick") => Outline::Thick, xt("Glass") => Outline::Glass),
    );
    if x.outline == Outline::Thick {
        l.toggle(xt("In two colours"), "", x.blend, |c| c.extras.blend ^= true);
    }
    if matches!(x.outline, Outline::Thick | Outline::Glass) {
        let w = x.line_width.clamp(1, 6);
        l.amount(xt("Outline thickness"), &format!("{w} px"), (w - 1) as f32 / 5.0, Slide::Extra(ExtraBar::LineWidth));
    }
    l.pick(
        xt("Title bars"),
        if smooth_core::i18n::language_code() == "en" { "For title bars drawn by Windows" } else { xt("Where Windows draws them. Many programs draw their own") },
        picks!(x.bars, extras.bars; xt("As always") => Bars::Windows, xt("Coloured") => Bars::Colour, xt("Glass") => Bars::Glass),
    );
    l.pick(xt("Corners"), "", picks!(x.corners, extras.corners; xt("As always") => Corners::Windows, xt("Round") => Corners::Round, xt("Small") => Corners::Small, xt("Square") => Corners::Square));
    let sheer = x.sheer.min(40);
    l.amount(xt("Window transparency"), &percent(sheer as f32), sheer as f32 / 40.0, Slide::Extra(ExtraBar::Sheer));
    if sheer > 0 {
        l.pick(xt("Apply glass to"), xt("Games and full-screen stay solid"), picks!(x.glass_all, extras.glass_all; xt("Explorer only") => false, xt("All windows") => true));
    }
    let liquid_on = x.outline == Outline::Glass || cfg.look.border == Border::Clear;
    if sheer > 0 || liquid_on {
        let vivid = x.glass_vivid.clamp(100, 200);
        l.amount(xt("Glass saturation"), &percent(vivid as f32), (vivid - 100) as f32 / 100.0, Slide::Extra(ExtraBar::Vivid));
        let shine = x.glass_shine.min(100);
        l.amount(xt("Glass shine"), &percent(shine as f32), shine as f32 / 100.0, Slide::Extra(ExtraBar::Shine));
    }
    if liquid_on {
        let refract = x.liquid_refract.min(100);
        l.amount(xt("Refraction & diffraction"), &percent(refract as f32), refract as f32 / 100.0, Slide::Extra(ExtraBar::Refract));
        l.toggle(xt("Light at the pointer"), xt("The glass shines where the mouse is"), x.glow, |c| c.extras.glow ^= true);
        if x.glow {
            let g = x.glow_strength.min(100);
            l.amount(xt("Strength of the light"), &percent(g as f32), g as f32 / 100.0, Slide::Extra(ExtraBar::Glow));
        }
        let sw_w = themes::LIQUID_TINTS.len() as f32 * 27.0 + 8.0;
        let now = themes::tint_now(&l.ui.st.cfg).to_string();
        if let Some(mut q) = l.row(xt("Liquid Glass tint"), &now, sw_w) {
            themes::draw_tint_swatches(l.ui, &mut q);
        }
        if !x.liquid_tint.is_empty() {
            let ts = x.liquid_tint_strength.min(100);
            l.amount(xt("Tint strength"), &percent(ts as f32), ts as f32 / 100.0, Slide::Extra(ExtraBar::TintStrength));
        }
    }
    let th = &l.ui.st.extras.themes;
    if th.windhawk.ready() {
        let on = x.deep_glass && th.windhawk.active();
        let sub = if th.wh_busy {
            xt("Applying in Windhawk…")
        } else if th.wh_err {
            themes::trouble(th)
        } else {
            xt("OS26 Liquid Glass inside Explorer (asks admin)")
        };
        l.switch(xt("Deep Explorer glass (Windhawk)"), sub, on, Act::Extra(Do::Themes(themes::Step::DeepGlass(!on))));
    } else if th.windhawk.can_add {
        l.button(xt("Deep Explorer glass (Windhawk)"), themes::adding(th), tr("Install"), Act::Extra(Do::Themes(themes::Step::DeepGlass(true))));
    } else {
        l.button(xt("Deep Explorer glass (Windhawk)"), xt("Optional: brings OS26 Liquid Glass inside Explorer"), xt("Get Windhawk"), Act::Url("https://windhawk.net/".into()));
    }
    l.toggle(xt("Windows takes over the colours"), xt("Light or dark, and the accent colour"), x.follow, |c| c.extras.follow ^= true);
    l.section(xt("Audio"));
    l.button(xt("Audio & Soundboard"), xt("Mic soundboard, per-app output routing and VU-meters"), xt("Choose"), Act::Open(What::Extra(Extra::Sound)));
    l.toggle(xt("Soundboard button on the bar"), xt("Quick access to your favourite sounds right above the bar"), x.board_bar, |c| c.extras.board_bar ^= true);
    l.toggle(xt("Keys for the first nine sounds"), crate::extras::sound::KEYS, x.board_keys, |c| c.extras.board_keys ^= true);
    l.toggle(xt("Private listening"), xt("Mutes automatically if your headphones disconnect"), x.private_audio, |c| c.extras.private_audio ^= true);
    l.toggle(xt("Own volume for each browser window"), xt("The wheel over its preview changes only that window"), x.browser_sound, |c| c.extras.browser_sound ^= true);
    if x.browser_sound {
        let linked = l.ui.st.extras.sound.linked;
        let sub = if linked { xt("Connected to the browser") } else { xt("For Brave, Chrome and Edge, added once") };
        l.button(xt("Browser extension"), sub, tr("Install"), Act::Extra(Do::Sound(crate::extras::sound::Step::Extension)));
        if !linked {
            l.note(&format!("chrome://extensions: {}", xt("Turn on developer mode there, then drag the folder “Smooth Opaline” onto that page")));
        }
    }
    l.section(xt("Files"));
    l.toggle(xt("Space shows the chosen file"), xt("In Explorer and on the desktop, without opening a program"), x.look, |c| c.extras.look ^= true);
    if x.look {
        l.toggle(xt("Play videos and music at once"), "", x.look_plays, |c| c.extras.look_plays ^= true);
    }
    l.button(xt("Convert files"), xt("Pictures, sounds, films, PDF and Office files"), xt("Choose"), Act::Extra(Do::Convert(convert::Step::Open)));
    l.button(if fr { "Téléchargements" } else { "Downloads" }, if fr { "Voir les fichiers reçus" } else { "See received files" }, xt("Choose"), Act::Extra(Do::Downloads(downloads::Step::Open)));
    l.toggle(xt("Convert with a right click"), xt("In Explorer; on Windows 11 below “Show more options”"), x.convert_menu, |c| c.extras.convert_menu ^= true);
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
    let every = if x.daily == Daily::Off { String::new() } else { format!("{}: {}", xt("A new one every day"), walls::daily_name(cfg)) };
    l.button(
        xt("Wallpapers from the internet"),
        if every.is_empty() { xt("Search millions of pictures, or your Wallpaper Engine") } else { &every },
        xt("Choose"),
        Act::Open(What::Extra(Extra::Walls)),
    );
    l.section(xt("OLED screens"));
    l.toggle(xt("Move the bar a little"), xt("By a pixel every two minutes, so that nothing burns in"), x.drift, |c| c.extras.drift ^= true);
    let min = |n: u32| format!("{n} {}", xt("min"));
    l.pick(xt("Fade the bar"), xt("While nobody touches the mouse or the keyboard"), picks!(x.fade, extras.fade; xt("Never") => 0, &min(1) => 1, &min(5) => 5, &min(15) => 15));
    l.section("Maintenance");
    l.toggle(xt("Automatic updates"), xt("Installs new fork versions in the background"), x.auto_update, |c| c.extras.auto_update ^= true);
    l.toggle(xt("Translate what is new online"), xt("Its public text goes to MyMemory, nothing else"), x.notes_online, |c| c.extras.notes_online ^= true);
}
