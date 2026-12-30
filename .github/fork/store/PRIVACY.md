# Privacy of the Smooth Opaline extension

The extension gives each browser window its own volume. For that it works together with the program Smooth Opaline on the same computer.

**It collects nothing and sends nothing to the internet.** There is no account, no advertising, no statistics and no server.

What it handles, all of it on your computer:

- **The titles of the pages in front.** When you turn the wheel over a window preview, Smooth Opaline sends the title of that window to
  the extension, which compares it with those of the open windows to find the right one. The answer is only how many windows matched and
  how loud they are now. No title and no address is sent back, stored or written to a log.
- **The sound of pages.** Its volume is changed inside the page. It is never recorded, read or sent.
- **The volume of each window**, kept until the browser is closed, and the number of the last version it tried to load. Nothing else is stored.

It needs access to all websites because any of them can play sound. It does not read or change what is written on them.

The source is open: [crates/extras/browser](https://github.com/smattoir/smooth/tree/main/crates/extras/browser).
Questions go to [the discussions](https://github.com/smattoir/smooth/discussions).

*31 December 2026*

## En français

L'extension donne à chaque fenêtre du navigateur son propre volume, avec le programme Smooth Opaline du même ordinateur. **Elle ne collecte
rien et n'envoie rien sur internet.** Le titre de la page au premier plan sert seulement à trouver la bonne fenêtre, sur votre ordinateur ;
aucun titre ni adresse n'en ressort ou n'est enregistré. Le son n'est jamais enregistré. Le volume de chaque fenêtre est oublié à la
fermeture du navigateur.
