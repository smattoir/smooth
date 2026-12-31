<p align="center"><img src="images/logo.png" width="112" alt=""></p>
<h1 align="center">Smooth Opaline</h1>
<p align="center">The Windows 11 taskbar, in liquid glass. One file, nothing to install.</p>
<p align="center"><a href="https://github.com/smattoir/smooth/releases/latest"><b>Download</b></a> · <a href="fork/CHANGELOG.md">What is new</a> · <a href="https://github.com/smattoir/smooth/discussions">Ideas and questions</a> · <a href="#en-français">Français</a></p>

![The bar with its glass islands](images/bar.png)

<sub>The pictures on this page are drawn by the program itself with made-up data. On a real screen the glass shows what is behind it.</sub>

A fork of [Smooth](https://github.com/fursonek/smooth), the floating glass bar, Start menu and Alt+Tab for Windows 11, written in Rust.
Opaline follows the original automatically and adds liquid glass, themes for the whole computer and a small set of desktop tools.

With [Scoop](https://scoop.sh): `scoop install https://github.com/smattoir/smooth/releases/latest/download/smooth-opaline.json`.
On a computer with an ARM processor, such as Snapdragon X, take `smooth-arm64.exe`.

**Try it without changing anything:** download `smooth.exe` and run `smooth.exe --try`. Close it, and Windows is as it was.

## What Opaline adds

### Liquid glass

Glass that catches the light at its edges and follows the pointer, with nine tints. Strength, shine and transparency are yours to set.

### Themes for all windows

<img src="images/themes.png" width="620" alt="The themes">

One click changes the bar, the outline and title bars of other programs, Explorer as glass, and the colours of Windows. One more click
brings back what you had. Made one of your own? Send it to a friend as a short code.

### A soundboard above the bar

<img src="images/soundboard.png" width="448" alt="The small soundboard">

Your own clips, played into your microphone through a virtual cable and into your headphones. Favourites are one click away, and
Ctrl + Alt + F1 to F9 play them while a game is in front. It needs a virtual cable such as [VB-Cable](https://vb-audio.com/Cable/).

### And the small things

| | |
|---|---|
| Preview | Space shows the chosen file, in Explorer and on the desktop |
| Converter | pictures, sounds, films, PDF and Office files, on your computer. Right-click a file in Explorer, or drop it on the panel. Documents need Microsoft Office or LibreOffice |
| Sound | the wheel over an app or one browser window changes its volume, an output for each program, live meters |
| Wallpapers | one search over Wallhaven, NASA, Bing, the paintings of the Cleveland Museum of Art and your own Wallpaper Engine; a new one every day if you like |
| Notes, emojis | next to what is there already, the notes stay on your computer |
| OLED screens | the bar moves by a pixel now and then, and fades when nobody is there |
| Languages | all 40 of Smooth. Most of them were translated by machine, corrections are welcome |

Everything is in **Settings → Extras**.

## Compared with the original

| | Smooth | Smooth Opaline |
|---|:---:|:---:|
| Bar, Start, Alt+Tab, quick settings, notifications | ✓ | ✓ |
| Updates of the original | ✓ | ✓, checked every six hours, taken over once all tests pass |
| Liquid glass that follows the pointer | – | ✓ |
| Themes for the windows of other programs | – | ✓ |
| Soundboard, output for each program | – | ✓ |
| File preview, converter, online wallpapers, notes | – | ✓ |

The original is smaller and has been used by many more people. If you want only the bar, take that one.

## Good to know

- **Windows may warn you.** The program is not signed, like the original. GitHub builds every version from this repository, and you can
  check that: `gh attestation verify smooth.exe -R smattoir/smooth`.
- **No code goes into other programs.** Smooth Opaline asks Windows to draw their frames differently and puts a window of its own below them.
  Windows of known game engines are left alone. One optional switch turns on a mod of [Windhawk](https://windhawk.net/). If you
  do not have it, one click downloads it from its makers and checks the files. That mod does go into Explorer, and Windows asks you first.
- **What goes to the internet.** The original's list is in [its README](../README.md). Opaline adds online wallpapers and sounds when you open them
  (what you search for goes to the banks named above, without an account),
  and MyMemory, which translates the public release notes and can be switched off.
- **Sounds and wallpapers from the online libraries** belong to whoever made them. Check before you use them in public.

## Thanks

To [fursonek](https://github.com/fursonek/smooth) and everybody who works on Smooth. Preview, converter, wallpapers and notes come from
[PixelPerch](https://github.com/Rover1218/PixelPerch) (MIT). Fixes proposed to the original and not merged there yet keep the name of their
author: `git log --grep '^Upstream-PR:'`. Free software under the [GPL 3.0](../LICENSE).

How the fork stays up to date, and how to add to it: [MAINTENANCE.md](fork/MAINTENANCE.md) (in French).

## En français

La barre de Windows 11 en verre liquide, dans un seul fichier. Opaline suit [Smooth](https://github.com/fursonek/smooth) automatiquement et ajoute le
verre liquide, des thèmes pour toutes les fenêtres, un soundboard, l'aperçu des fichiers avec Espace, un convertisseur, des fonds d'écran et
des notes. [Téléchargez `smooth.exe`](https://github.com/smattoir/smooth/releases/latest) et lancez `smooth.exe --try` pour l'essayer sans
rien changer à Windows. Le programme parle français, et tout se règle dans **Paramètres → Extras**.
