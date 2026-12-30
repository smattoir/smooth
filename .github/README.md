# Smooth, fork de smattoir

Fork de [fursonek/smooth](https://github.com/fursonek/smooth) (GPL-3.0) qui suit l'original automatiquement et y ajoute quelques fonctions.
Le mode d'emploi du programme est le [README d'origine](../README.md).

[Télécharger la dernière version](https://github.com/smattoir/smooth/releases/latest). Un seul fichier, sans installation. `smooth.exe --try`
l'essaie sans rien changer à Windows.

## Ce que le fork ajoute

Tout se règle dans **Paramètres → Extras**.

| | |
|---|---|
| Recherche | une loupe au choix à la place de l'icône Démarrer |
| Thèmes | dont **Liquid Glass** (suit le mode clair/sombre de Windows), accessible par clic droit sur la barre ou Paramètres → Apparence, avec curseurs de transparence, brillance, saturation et épaisseur |
| Fenêtres | contour actif (fin, épais ou liseré verre), barres de titre colorées ou en verre, coins, fenêtres en verre (Explorateur ou toutes) et pont optionnel Windhawk (`OS26 Liquid Glass`) |
| Pointeurs | ceux de Windows, ou un dossier de fichiers `.cur` et `.ani` |
| Aperçu | Espace montre le fichier choisi dans l'Explorateur ou sur le bureau |
| Convertisseur | images, sons, vidéos, PDF et documents Office, sur l'ordinateur ; les documents demandent Microsoft Office ou LibreOffice |
| Fonds d'écran | de Bing, Unsplash et Wallhaven, avec un nouveau chaque jour si on veut ; le vôtre est gardé |
| Notes | dans le panneau d'accueil, elles restent sur l'ordinateur |
| Audio & Soundboard | molette et barre de volume sur les aperçus de fenêtres, routage par appli, VU-mètres en direct, écoute privée casque et Soundboard micro (double sortie câble virtuel + retour casque) |
| Émojis | à côté du presse-papiers, avec Win + V |
| Écrans OLED | la barre bouge d'un pixel et s'estompe quand il n'y a personne ; à activer |

L'aperçu, le convertisseur, les fonds d'écran et les notes viennent de [PixelPerch](https://github.com/Rover1218/PixelPerch) (MIT), adaptés à Smooth.

Il contient aussi des corrections proposées à l'original et pas encore reprises, chacune avec son auteur :
`git log --grep '^Upstream-PR:'`.

## Fenêtres des autres programmes

Aucun code n'entre dans les autres programmes. Smooth demande à Windows de dessiner leur cadre autrement, et pose sa propre fenêtre juste en dessous
pour le contour épais et le verre. Ce qui a été changé est noté sur la fenêtre elle-même, ce qui permet de le défaire aussi après un plantage. Les
fenêtres des moteurs de jeu connus ne sont pas touchées. Tout est dans `crates/extras/src/panes/`.

## Antivirus

Le programme n'est pas signé, comme l'original : Windows peut donc afficher un avertissement au premier lancement. Chaque version est compilée par
GitHub à partir de ce dépôt, et cela se vérifie : `gh attestation verify smooth.exe -R smattoir/smooth`.

## Synchronisation

[`fork.yml`](workflows/fork.yml) tourne toutes les six heures :

1. il fusionne la dernière version publiée de l'original ou, si elle est déjà là, son `main` ;
2. il lance tous les tests sur le résultat, sans rien pousser ;
3. si tout passe, `main` avance. Sinon rien ne bouge, et l'issue « Synchronisation bloquée » dit ce qu'il reste à faire. Elle se ferme toute seule.

[`merge.py`](fork/merge.py) règle seul la plupart des conflits. Il rend une correction empruntée quand l'original la reprend ou qu'elle gêne, puis
fusionne mot par mot les lignes que les deux ont changées. Il vérifie ensuite que chaque ligne du fork est encore dans la même fonction.

Pour la lancer tout de suite : `gh workflow run fork.yml -R smattoir/smooth`.

GitHub arrête une tâche planifiée quand un dépôt public n'a eu aucune activité depuis 60 jours. Pour la relancer :
`gh workflow enable fork.yml -R smattoir/smooth`, ou le bouton de l'onglet Actions.

## Versions

À chaque version de l'original, le fork publie la sienne : 0.7.1 donne 0.7.100, puis 0.7.101, 0.7.102… pour les changements propres au fork.
Le numéro n'est écrit que pendant la compilation, jamais dans `Cargo.toml`. La mise à jour intégrée au programme regarde les versions de ce fork,
sinon elle remplacerait le programme par celui de l'original.

Pour publier un changement du fork :

1. l'écrire dans [`fork/CHANGELOG.md`](fork/CHANGELOG.md), sous le numéro qui vient ;
2. `gh workflow run fork.yml -R smattoir/smooth -f release=true`.

## Ajouter une fonction sans casser la synchronisation

L'original change très vite, surtout `shell/src/app.rs`, `config.rs`, `state.rs`, `views/settings.rs` et les fichiers de langue. Donc :

- le code du fork va dans ses propres fichiers, ou mieux dans son propre crate sous `crates/` ;
- dans les fichiers de l'original, seulement les quelques lignes qui l'appellent ;
- dans un `enum` de l'original, notre variante va juste après la première, et dans un `match`, notre cas va en premier : l'original ajoute les siens à la fin ;
- les textes du fork passent par `xt("…")` et `crates/extras/lang/`, pas par les fichiers de langue de l'original ;
- ne pas reformater, renommer ni déplacer ce qui vient de l'original ;
- une correction empruntée est un seul commit, avec son auteur et la ligne `Upstream-PR: <numéro>` ;
- du code repris de PixelPerch garde sa notice de copyright dans le fichier.

## Fichiers propres au fork

| | |
|---|---|
| `.github/README.md`, `.github/fork/`, `.github/workflows/fork.yml` | ce texte, les changements et la synchronisation |
| `crates/extras/` | les fonctions, sans leur affichage |
| `crates/shell/src/extras/` | leur affichage |
| `crates/core/src/extras.rs`, `crates/compose/src/more.rs` | leurs réglages, et ce qu'il leur faut pour dessiner |
| `crates/core/src/release.rs` | une ligne : `REPO` désigne ce fork |
