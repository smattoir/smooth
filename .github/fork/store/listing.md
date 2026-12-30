# What goes into the Chrome Web Store

`python .github/fork/store/make.py <smooth.exe> <folder>` makes the package and the pictures. The store gives the extension a key: put it
into `manifest.json`, and what follows from it into `ORIGIN` in `browsers.rs`, so that both ways of adding it have the same name.

Category: Tools · Privacy policy: https://github.com/smattoir/smooth/blob/main/.github/fork/store/PRIVACY.md
Home page: https://github.com/smattoir/smooth · Support: https://github.com/smattoir/smooth/discussions

## Description, English

Windows has one volume for the whole browser. With this extension each browser window has its own.

Turn the mouse wheel over the preview of a window on the Smooth Opaline bar, and only that window gets quieter or louder. The film stays loud while the music in the other window goes down.

• The page keeps its own volume slider
• New tabs are as loud as their window
• A click on the icon brings a window back to 100 %

It needs Smooth Opaline, a free and open source taskbar for Windows 11: https://github.com/smattoir/smooth
There, switch on Settings → Extras → Own volume for each browser window. Without that program the extension does nothing.

No account, no advertising, no statistics. Nothing leaves your computer.

## Description, French

Windows n'a qu'un volume pour tout le navigateur. Avec cette extension, chaque fenêtre a le sien.

Tournez la molette sur l'aperçu d'une fenêtre dans la barre Smooth Opaline : seule cette fenêtre devient plus ou moins forte. Le film reste fort pendant que la musique de l'autre fenêtre baisse.

• La page garde son propre réglage de volume
• Les nouveaux onglets suivent le volume de leur fenêtre
• Un clic sur l'icône remet la fenêtre à 100 %

Il faut Smooth Opaline, une barre des tâches gratuite et libre pour Windows 11 : https://github.com/smattoir/smooth
Activez-y Paramètres → Extras → Un volume pour chaque fenêtre du navigateur. Sans ce programme, l'extension ne fait rien.

Aucun compte, aucune publicité, aucune statistique. Rien ne quitte votre ordinateur.

## Privacy tab

**Single purpose:** Gives each browser window its own volume, set with the mouse wheel over the preview of that window in the Smooth Opaline taskbar on the same computer.

**nativeMessaging:** Smooth Opaline, the taskbar on the same computer, tells the extension which window to make louder or quieter. The extension answers with the number of windows found and their volume. It is the only connection it has.

**tabs:** To find the browser window the user points at, the title of the window is compared with the titles of the active tabs, and the volume is applied to all tabs of that window. Titles are not stored and not sent anywhere.

**scripting:** After installation the volume control is added to the pages that are open already, so that they do not have to be loaded again.

**storage:** The volume of each window until the browser is closed, and the number of the last version it tried to load.

**alarms:** Once a minute the extension looks whether Smooth Opaline has been started, if it is not connected.

**Host permissions:** Any website can play sound. The scripts change only the volume of audio and video elements and of Web Audio. They do not read or change the content of pages.

**Remote code:** No.

**Data usage:** Nothing is collected. All three statements at the end are true.

## For the reviewer

1. Download smooth.exe from https://github.com/smattoir/smooth/releases/latest and start it on Windows 11.
2. Open its settings with a right click on the bar, then Extras, and switch on “Own volume for each browser window”.
3. Open two browser windows with a film in each. Within a minute the settings say “Connected to the browser”.
4. Point at the browser on the bar and turn the wheel over one of the previews. Only that window changes.
