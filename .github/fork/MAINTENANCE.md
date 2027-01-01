# Entretien du fork

## Synchronisation

[`fork.yml`](../workflows/fork.yml) tourne toutes les six heures :

1. il fusionne la dernière version publiée de l'original ou, si elle est déjà là, son `main` ;
2. il lance tous les tests sur le résultat, sans rien pousser ;
3. si tout passe, `main` avance. Sinon rien ne bouge, et l'issue « Synchronisation bloquée » dit ce qu'il reste à faire. Elle se ferme toute seule.

[`merge.py`](merge.py) règle seul la plupart des conflits. Il rend une correction empruntée quand l'original la reprend ou qu'elle gêne, puis
fusionne mot par mot les lignes que les deux ont changées. Il vérifie ensuite que chaque ligne du fork est encore dans la même fonction.

Pour la lancer tout de suite : `gh workflow run fork.yml -R smattoir/smooth`.

GitHub arrête une tâche planifiée quand un dépôt public n'a eu aucune activité depuis 60 jours. Pour la relancer :
`gh workflow enable fork.yml -R smattoir/smooth`, ou le bouton de l'onglet Actions.

## Versions

À chaque version de l'original, le fork publie la sienne : 0.7.1 donne 0.7.100, puis 0.7.101, 0.7.102… pour les changements propres au fork.
Le numéro n'est écrit que pendant la compilation, jamais dans `Cargo.toml`. La mise à jour intégrée au programme regarde les versions de ce fork,
sinon elle remplacerait le programme par celui de l'original.

Pour publier un changement du fork :

1. l'écrire en anglais dans [`fork/CHANGELOG.md`](CHANGELOG.md), sous le numéro qui vient, et en français dans [`CHANGELOG.fr.md`](CHANGELOG.fr.md), un point par ligne ;
2. `gh workflow run fork.yml -R smattoir/smooth -f release=true`.

Lorsqu’une bêta locale n’a pas été publiée, regrouper ses nouveautés dans les deux journaux sous le numéro qui sera diffusé.
Passer ce numéro avec `-f version=0.7.129` en plus de `-f release=true` pour sauter la bêta.
Le numéro doit dépasser la dernière publication et rester dans la série de la version d’origine. Sans cette option, le calcul habituel s’applique.

## Ajouter une fonction sans casser la synchronisation

L'original change très vite, surtout `shell/src/app.rs`, `config.rs`, `state.rs`, `views/settings.rs` et les fichiers de langue. Donc :

- le code du fork va dans ses propres fichiers, ou mieux dans son propre crate sous `crates/` ;
- dans les fichiers de l'original, seulement les quelques lignes qui l'appellent ;
- dans un `enum` de l'original, notre variante va juste après la première, et dans un `match`, notre cas va en premier : l'original ajoute les siens à la fin ;
- les textes du fork passent par `xt("…")` et `crates/extras/lang/`, pas par les fichiers de langue de l'original ;
- ne pas reformater, renommer ni déplacer ce qui vient de l'original ;
- une correction empruntée est un seul commit, avec son auteur et la ligne `Upstream-PR: <numéro>` ;
- du code repris de PixelPerch garde sa notice de copyright dans le fichier.

## Windhawk

`crates/extras/src/panes/hawk.rs` nomme une version précise de Windhawk et de son mod, avec leurs empreintes. Pour en prendre une plus
récente : changer les adresses, `VERSION` et les empreintes, puis lancer à la main le workflow `windhawk`, qui fait l'installation sur un
Windows vierge. Une fois installé, Windhawk se met à jour lui-même.

## Fichiers propres au fork

| | |
|---|---|
| `.github/README.md`, `.github/fork/`, `.github/workflows/fork.yml` | ce texte, les changements et la synchronisation |
| `crates/extras/` | les fonctions, sans leur affichage |
| `crates/extras/browser/` | l'extension pour Brave, Chrome et Edge ; l'essayer avec `node .github/fork/browser.mjs <navigateur.exe> <smooth.exe>`, et changer sa version dans `manifest.json` à chaque modification |
| `crates/shell/src/extras/` | leur affichage |
| `crates/core/src/extras.rs`, `crates/compose/src/more.rs` | leurs réglages, et ce qu'il leur faut pour dessiner |
| `crates/core/src/release.rs` | une ligne : `REPO` désigne ce fork |
