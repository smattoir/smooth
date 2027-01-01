# What this fork changes

What stands below a version becomes the text of its release, and what the program shows before it updates. The same in French is
in [CHANGELOG.fr.md](CHANGELOG.fr.md). The changes of the original follow after it, see [CHANGELOG.md](../../CHANGELOG.md).
Versions up to 0.7.111 are only in French.

## 0.7.129

### Added

- Create separate still-image compositions for the optional Opaline screensaver and the Windows lock-screen background. Arrange up to four images, adjust each crop and preview portrait or ultrawide layouts.
- Rotate saved screensaver compositions, with optional gentle motion, clock, date and ISO week number. Adjust an image's framing for a specific display while keeping a shared fallback.
- Export a PNG for Win+L and, where Windows supports it, apply it to the lock-screen background. Windows keeps its own sign-in controls and clock.

- Hover over a theme or scene to preview it on your desktop. Move away to restore your previous style. Smart Match can follow your wallpaper colours.
- Save up to twelve scenes and activate them by hour or mode. Link a workspace to reposition open windows when you click Apply.
- In Community, explore eight catalogue scenes even offline, refresh the collection on demand or paste a code shared by a friend.
- Choose communication devices and per-app volume levels for each mode. Audio settings stay on this PC.
- Under Quick actions, customise Smart Dock pins for the active app. Open apps remain accessible.
- When a mode starts, reposition open windows, start a focus timer in Work or bring OBS Studio forward in Streaming. These optional actions pause in privacy mode.
- Follow the size of ongoing downloads in Activities. When an app exposes a supported call button, click twice to confirm answering or hanging up.
- Add rain, snow, particles or parallax lights. The bar can respond to music and inactive windows can dim. Effects pause on battery and when a game is detected.
- Review downloads from the last seven days, check their destinations and sort the files you select. Automatic sorting of future downloads is optional.
- Share mode settings with a code and review them before applying. Apps, audio devices and workspaces stay local.
- Open themes, scenes and the soundboard from Home. Extras now guides you through adding sounds and setting up microphone output.
- Set windows aside, create quick actions, copy text from the screen and edit clipboard items before copying them again.
- Transfer files between your PC and a phone over the local network. Check activities in the pill and place widgets on the desktop.
- Aurora now moves. Paper, Bubble, Frutiger Aero, Pixel and Zen join the theme gallery.

### Fixed

- With Step aside for games enabled, the bar hides on the screen of a recognised foreground borderless game, even when its window falls a few pixels short of the screen edge. The bar remains available on other screens.
- A late catalogue refresh keeps the scene being tried until you install or cancel it.
- The Activities pill avoids rebuilding its rows just to size itself and draw its header.
- Calendar, Settings, themes and soundboard guides keep their controls within reach on small screens and at high display scaling.
- Privacy mode hides open workspace and app lists. Restoring a layout accounts for window handles that Windows has reused.
- Automatic sorting skips hidden files and respects manual selections. Link extraction recognises adjacent addresses.
- A late wallpaper download can no longer reapply a cancelled style or an expired automatic selection.
- CSV to Excel conversion recognises commas, semicolons and tabs even when Windows uses a different separator.
- Widgets return to the right screen after renumbering when Windows provides a stable display ID. The audio list also refreshes when a device is removed.
- Widgets now follow the coordinates of each drag event even when Windows cannot report the current pointer position.
- Smart Dock uses the point where you release a pin even during a fast drag. Switching profiles mid-drag leaves the new profile’s pins in place.
- Quick OCR cancels the selection if another window takes mouse capture.

## 0.7.127

### Fixed

- Bubbles that sometimes stayed joined when the pointer left the bar now separate again, even after the content changes, a mouse button is released outside the bar or a drag ends.

## 0.7.126

### Fixed

- When neighbouring bubbles touch on a horizontal bar, they form a single glass surface. Outlines, reflections and shadows follow the outer edge until the bubbles separate.

### Added

- Smart Drop offers actions when you drop files on the bar. Convert files by type, retry failed conversions, create a ZIP or share the selection through Windows. Power Rename previews new names and blocks conflicts before renaming.
- Workspaces remember window layouts across monitors. You can also reopen recognised apps. If a monitor is missing, its windows move to the main display.
- Gaming, Work, Cinema and Streaming modes adjust animations, the bar and Opaline alerts. Switch manually or link a mode to an app.
- Each mode can select an audio output, its volume and a microphone. Focus Audio can lower other apps to 30% of their volume when Discord, Teams, Zoom or Skype use the microphone, even outside a call.
- Privacy mode hides window titles, previews and alerts in Opaline. Sharing detection can miss some captures. Before sharing sensitive content, turn it on manually and check the preview. Windows notifications and other apps remain visible.
- The wallpaper gallery offers seven sources, filters and favourites. Steam Workshop and Coverr require your own keys. Pair a theme with a favourite or match the wallpaper colours.
- Four new styles join Liquid Glass. Shared theme codes now remember your choice of Soft Clay, Aurora, Obsidian, Cyberpunk or Liquid Glass.

## 0.7.125

### Added

- Wallpapers have a search field. One search asks Wallhaven, NASA, Bing and the open collection of the Cleveland Museum of Art at once and shows what they have in one list. Common words can be typed in your own language.
- Whoever has Wallpaper Engine finds the wallpapers installed there in the same list and in a section of their own. A click has Wallpaper Engine show them, and starts it if need be. Those rated for adults or teenagers are left out.
- New sections with a bit of everything and with paintings, a button for a surprise, more pictures at the end of the list, and a new wallpaper every day about whatever you searched for.
- Files are converted from where they are: with a right click in Explorer (on Windows 11 below "Show more options"), by dropping them on the panel, with a button next to files in the stash, and from the menu of the bar. The right click can be switched off in the settings under Extras.

### Changed

- The sections "Photos" and "Ghibli" are only shown to those who have chosen them for every day.

## 0.7.124

### Added

- The bar behaves like water. When icons grow, the islands next to them come closer, run together like drops, and let go of each other
  afterwards. The island under the pointer swells a little and touches its neighbours, and the surface rises where the pointer is.

### Fixed

- Icons did not move apart when one end of the bar was at the edge of the screen. Everything on that side now gets a little narrower
  instead, so there is room on a full bar too.
- The wave stays exactly with the pointer. Before, every step of the mouse slowed it down, and it stuttered.

## 0.7.123

### Added

- The icons of the bar move as in a dock. The one under the pointer grows, its neighbours make room, and the bar gets longer with them.
  *Settings → Extras → Icons like in a dock* sets everything for it in one click: up to twice as large, with a hop and names.
- Previews of windows come out of their icon and go back into it.
- Icons can grow up to 2.4 times, before it was 1.8.

### Changed

- The wave follows the pointer softly instead of sticking to it, and names and previews stay clear of the largest icon.
- Both can be switched off in *Settings → Extras*. Nothing moves when Windows is set to show no animations.

## 0.7.122

### Added

- Share a theme with a friend. *Copy* in the themes window puts a short code on the clipboard; your friend copies the message with it
  and presses *Paste* there. It holds only colours and numbers, nothing about you, and your own look comes back with one click.
- There is a version for computers with an ARM processor, such as those with a Snapdragon X, and one command installs Smooth Opaline
  with Scoop.

## 0.7.121

### Fixed

- With see-through windows, a film in full screen let the wallpaper through. It is solid now, and the glass comes back when the film
  leaves the full screen.

## 0.7.120

### Added

- The wheel over the preview of one browser window can change the sound of only that window. Windows cannot do this, so it takes a
  small extension that comes with the program: switch on *Own volume for each browser window* under Extras, and add it once in Brave,
  Chrome or Edge. The wheel over the icon still changes the whole browser, and without the extension nothing changes.
- The extension only sets the volume. It sends nothing to the internet, and no title or address of a page leaves the browser.
- It gets along with the separate program Monolithe, from its version 1.42.1 on: tabs that one plays are turned there, all others here.

## 0.7.119

### Changed

- The volume is only shown on the card in the middle above the bar, also while the previews of an app are open. The previews have no
  volume bar of their own any more; it comes back when the card is switched off under Extras.

## 0.7.118

### Changed

- The volume is shown on a small card in the middle above the bar, in front of all windows. It is not shown a second time while the
  previews of the app, which have a slider, are open. Under Extras it can go back into the pill.

### Fixed

- Apple Music and other apps whose sound comes from a helper follow the wheel and have a volume bar too.
- The previews of several minimised windows no longer all show the same cover of what is playing.

## 0.7.117

### Added

- Turn the mouse wheel over the icon of an app on the bar to make that app louder or quieter. Over the preview of one window it is
  only that window, if the program has a separate sound for each; browsers have a single one for all their windows. It is on from
  now on, and can be switched off under Apps and windows, "Scrolling over an app".

- Tray icons pinned to the bar are next to the weather and the clock, and no longer on their own. They can be an island of their own
  again under Islands.

### Fixed

- Apps that play on another output than the default one, such as a browser sent to a headset, have their volume bar and follow the
  wheel too.
- With transparent windows, the window behind could suddenly be read through the one in front. The glass between the two is put back
  at once now when another window gets in there.
- Volumes are whole numbers.
- The tips of the player buttons under the previews were cut off by the pictures. They are gone; the symbols say enough.

## 0.7.116

### Changed

- The settings behave like a window. Click another one and they go behind it; Alt+Tab, the bar or a click brings them back exactly as
  they were. The same goes for the themes, the sounds, the wallpapers and the converter.
- Alt+Z brings back the panel you were in, such as the themes, and not only the settings.

## 0.7.115

### Added

- The light that follows the pointer on Liquid Glass has a switch and a strength of its own, under Extras.
- Windhawk with one click: if it is missing, Smooth downloads it and its mod for Explorer from the official sites, checks both and
  turns the deep glass on. Windows asks for permission once.
- The settings open where you left them: the same page, the same place, and what you had looked for. Alt+Z brings them back for two
  minutes after they closed. It can be switched off under Shortcuts.

## 0.7.114

### Changed

- The Liquid Glass tint follows your accent colour from the start. You can pick another colour or switch it off, and the settings say
  which one is chosen.
- The tint is easier to see, even at a low strength.

### Fixed

- Choosing another tint changes the bar and the panels right away. Before, nothing happened until something else was changed.
- The small tips over buttons no longer have a glass edge that is too thick for them.

## 0.7.113

### Fixed

- Switching the Windhawk glass off no longer makes the open folders crash. Explorer starts again for that, which takes a few seconds,
  and the folders that were open come back. It waits while Explorer copies files.

## 0.7.112

### New

- This fork is called Smooth Opaline now, and has an icon of its own. Settings and files stay where they are.
- The Soundboard can be played with keys while a game or a call is in front: Ctrl + Alt + F1 to F9 for the first nine sounds, F10
  stops them. Switch it on in Settings → Extras.
- Sounds can be renamed, with the pencil on each of them.
- Whether release notes are translated on the internet is a setting now, in Settings → Extras.

### Fixed

- The switch for the Windhawk glass no longer runs a script as administrator. Another program could have exchanged that script
  while Windows asked for permission.

## 0.7.111

### Nouveau

- **Traduction complète dans les 40 langues de Smooth** : toute l'interface du fork (Thèmes, Liquid Glass, Soundboard, Routage
  audio, Fonds d'écran, Convertisseur, Aperçu, Notes, Émojis, Extras) parle désormais les 40 langues de Smooth au lieu du
  français/anglais uniquement.
- **Notes de mise à jour traduites automatiquement dans la langue choisie** : dans la fenêtre de mise à jour, les sections du
  **Fork Smooth** et de **Smooth original** s'affichent automatiquement dans la langue active de l'application (titres traduits
  localement + traduction en arrière-plan mise en cache sur le disque).

## 0.7.110

### Amélioré

- **Confirmation sur *Rechercher une mise à jour*** : cliquer sur *Rechercher une mise à jour* n'installe plus tout seul ; si
  une nouvelle version existe, la fenêtre de mise à jour s'ouvre avec les nouveautés pour te laisser accepter (*Mettre à jour
  maintenant*) ou refuser (*Pas maintenant*). Si tu es déjà à jour, rien ne s'affiche.
- **Case à cocher *Installer les prochaines mises à jour automatiquement*** directement dans la fenêtre de mise à jour
  (désactivée par défaut, et décochable à tout moment dans **Paramètres → À propos** ou **Paramètres → Extras**).
- **Fenêtre des nouveautés après chaque mise à jour** : une fois la mise à jour terminée (manuelle ou automatique), la petite
  fenêtre des nouveautés s'affiche au redémarrage avec les changements du **Fork Smooth** et ceux de **Smooth original** réunis.

## 0.7.109

### Nouveau

- **Mini-fenêtre rapide Soundboard depuis la barre** : une icône micro directement sur la barre (et dans *Son*) ouvre un petit
  panneau compact Liquid Glass juste au-dessus de la barre avec tes sons et tes **Favoris ★** en 1 clic (désactivable dans
  Paramètres → Extras → Audio).
- **Choix libre du périphérique de retour** : choisis exactement le casque ou les enceintes pour le retour local (*M'entendre
  aussi*) et la pré-écoute de la bibliothèque en ligne (ou laisse sur *Par défaut* pour suivre Windows).
- **Favoris ★ sur le Soundboard** : épingle tes meilleurs sons avec l'étoile, ils passent en tête et disposent d'un filtre
  *Favoris / Tous* dans le grand panneau comme dans la mini-fenêtre de la barre.

### Amélioré

- **Voicemod Tuna** : tri par téléchargements populaires (`sort=downloads`) dans les catégories pour afficher de vrais sons
  viraux au lieu de doublons nommés « meme ».

## 0.7.108

### Corrigé

- **Désactivation de Windhawk `OS26 Liquid Glass`** : arrête désormais Windhawk proprement (`-exit -wait` puis arrêt sans `-Force`)
  *avant* de remettre les réglages dans le registre, sans déclencher de rechargement XAML en plein déchargement — ce qui évite
  l'erreur `0xc0000005` de `explorer.exe` quand une fenêtre de l'Explorateur est ouverte.

## 0.7.107

### Nouveau

- **Bibliothèques Soundboard en ligne** (inspirées de Monolithe, dans clic droit → *Soundboard* → onglet *En ligne*) : recherche et
  catégories rapides (*FR, Monde, Gaming, Mèmes, SFX, Anime*) sur **Voicemod Tuna** (avec vignettes) et **MyInstants**, pré-écoute
  locale isolée au casque (sans jamais fuiter dans le micro), et ajout en 1 clic dans votre Soundboard.
- **Moteur optique Liquid Glass sur GPU** (barre, îlots, panneaux et menus Smooth) : réfraction lumineuse sur la bordure courbée,
  biseau Fresnel avec diffraction chromatique prismatique sur les bords arrondis, et reflet spéculaire + liseré lumineux qui
  suivent la souris en temps réel au survol.
- **Teinte Liquid Glass** : choisissez un verre cristal pur, automatique (fond d'écran) ou teinté (*Bleu glacier, Cyan,
  Améthyste, Rose, Émeraude, Ambre, Fumé*) avec curseur d'intensité et curseur *Réfraction et diffraction* (0–100 %).
- **Raccourci Windhawk `OS26 Liquid Glass` directement dans Thèmes** : activez ou coupez le verre profond de l'Explorateur en un
  clic là où vous choisissez le thème Liquid Glass, sans aller chercher dans Extras.

## 0.7.106

### Nouveau

- **Contrôle audio sur les aperçus de fenêtres** : tourner la molette sur un aperçu règle directement le volume de cette
  application, et une barre audio compacte (bouton Muet, curseur, VU-mètre et %) apparaît en bas de l'aperçu dès que l'appli
  joue du son.
- **Soundboard pour le micro** (clic droit sur la barre → *Soundboard*, ou recherche `Soundboard`) : ajoutez vos clips
  MP3/WAV/FLAC/OGG/M4A, envoyez-les en simultané vers votre câble virtuel micro (VB-Cable, VoiceMeeter…) et en retour casque,
  avec volume dédié et bouton *Tout arrêter*.
- **Routage de sortie par application** (onglet *Routage par appli* et bouton dans *Son* `Win + Ctrl + V`) : envoyez chaque
  application sur le casque ou les enceintes de votre choix en un clic (API native Windows 11, inspirée de Monolithe).
- **VU-mètres en direct** sur chaque application dans le mixeur *Son* et dans *Routage par appli*.
- **Écoute privée casque** (optionnelle, dans Paramètres → Extras → Audio) : coupe automatiquement le son si votre casque se
  débranche pour éviter une bascule surprise sur les enceintes, puis le remet au rebranchement.
- **Mises à jour automatiques** (activées par défaut, réglables dans Paramètres → Extras) : télécharge et applique les nouvelles
  versions automatiquement en arrière-plan. Le raccourci *Rechercher une mise à jour* dans le clic droit vérifie désormais
  silencieusement et n'ouvre la fenêtre que si une nouvelle version est disponible.

## 0.7.105

### Nouveau

- Raccourci **Rechercher une mise à jour** directement dans le clic droit sur la barre (lance la vérification tout de suite et
  ouvre la fenêtre de mise à jour).

### Amélioré

- Toutes les fenêtres et menus de Smooth (barre, Démarrer, Accueil, Paramètres, Thèmes, menus clic droit, notifications) suivent
  désormais fidèlement chaque thème : verre encore plus clair avec reflet lumineux et cartes givrées en **Liquid Glass**, et
  liseré dégradé assorti pour **Néon**, **Dracula**, **Coucher de soleil**, **Nuit**, etc.

## 0.7.104

### Nouveau

- **Accès rapide** : *Thèmes*, *Fonds d'écran* et *Extras* directement dans le clic droit sur la barre, et un bouton *Thèmes et
  fenêtres* tout en haut de Paramètres → Apparence.
- **Curseurs de réglage du thème en direct** dans Paramètres → Extras : transparence de la barre Smooth, transparence des fenêtres
  (0–40 %), brillance/reflet Liquid Glass (0–100 %), saturation du verre (100–200 %), épaisseur du contour (1–6 px) et mode
  *Comme Windows / Sombre / Clair*.
- **Rendu Liquid Glass renforcé** sur la barre et les panneaux Smooth (reflet lumineux sur le haut et bordure verre modulés par
  la brillance).
- **Verre profond Explorateur (Windhawk)**, optionnel (désactivé par défaut) : active le vrai thème `OS26 Liquid Glass` à
  l'intérieur de l'Explorateur via Windhawk tout en coupant les mods barre/Démarrer de Windhawk qui gêneraient Smooth, et remet
  tout comme avant à la désactivation ou sur « Le vôtre ».

## 0.7.103

### Nouveau

- Thème **Liquid Glass** (dans Paramètres → Extras → Thèmes, ou en tapant « Thèmes » dans la recherche) : suit automatiquement le
  mode clair/sombre de Windows comme la barre Smooth, passe la barre et les panneaux en verre clair avec bordure lumineuse, ajoute
  un liseré lumineux effet verre autour de la fenêtre active, et applique le flou de verre aux fenêtres (Explorateur ou toutes les
  fenêtres, en laissant les jeux et le plein écran opaques).
- Le thème « Comme le fond d'écran » suit aussi désormais le mode clair/sombre de Windows.

### Modifié

- La loupe ne s'affiche plus en double à côté de Démarrer : vous pouvez choisir entre l'icône Smooth, la loupe, les carrés, une
  image ou aucun bouton (dans Paramètres → Démarrer et recherche, ou Paramètres → Extras).

## 0.7.102

### Nouveau

- Une loupe à côté de Démarrer ouvre la recherche. Elle se retire dans Paramètres → Extras.
- Des thèmes pour tout l'ordinateur : un clic change les couleurs de Smooth, les fenêtres des autres programmes et les couleurs de
  Windows, et « Le vôtre » remet tout comme avant. Il y en a onze, et tout se règle aussi une chose à la fois.
- Un contour autour de la fenêtre active, fin ou épais, d'une couleur ou en dégradé.
- Des barres de titre colorées ou en verre, là où un programme garde celle de Windows, et des coins ronds, petits ou carrés.
- L'Explorateur en verre : ses dossiers laissent voir, en flou, ce qui est derrière.
- Des pointeurs de souris : ceux de Windows, et ceux que vous ajoutez depuis un dossier.

Rien de cela n'est activé au départ, sauf la loupe. Smooth n'injecte aucun code dans les autres programmes et laisse les jeux
tranquilles. Quand il se ferme, les fenêtres et les couleurs de Windows redeviennent comme avant.

## 0.7.101

### Nouveau

- La touche Espace montre le fichier choisi dans l'Explorateur ou sur le bureau, sans ouvrir de programme : images, vidéos,
  musique, PDF, textes, dossiers, archives, Word, Excel et PowerPoint. L'aperçu suit quand vous passez à un autre fichier.
- Un convertisseur pour les images, les sons, les vidéos, les PDF et les documents Office. Tout se fait sur l'ordinateur et les
  originaux restent tels quels. Pour les documents, il faut Microsoft Office ou LibreOffice.
- Des fonds d'écran en ligne, de Bing, Unsplash et Wallhaven, avec un nouveau chaque jour si vous voulez. Le vôtre est gardé.
- Des notes dans le panneau d'accueil. Elles restent sur cet ordinateur.
- Des émojis et des caractères spéciaux à côté de ce qui a été copié, avec Win + V.
- Pour les écrans OLED, la barre peut se déplacer d'un pixel toutes les deux minutes et s'estomper quand il n'y a personne.
- Tout cela se règle dans Paramètres → Extras. La recherche de Démarrer trouve aussi le convertisseur, les fonds d'écran et les
  émojis.

### Corrigé

Quatorze corrections proposées à l'original, en attendant qu'il les reprenne. Les plus visibles :

- La mise à jour attend que l'ancien programme soit terminé avant de le remplacer.
- La barre se redessine aussi quand l'affichage de Windows est réinitialisé, au lieu de rester figée.
- La barre ne disparaît plus à cause d'une fenêtre plein écran invisible, comme celles qui affichent quelque chose par-dessus les
  jeux.
- Les mesures de la barre ne se figent plus.
- Une notification reste affichée tant que la souris est dessus.
- Les adresses qui contiennent un mot de passe ne sont plus retenues.
- La recherche comprend « 15% de 80 » et ouvre les adresses de plus de pays, dont .be, .ca et .lu.
