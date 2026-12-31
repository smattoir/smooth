# Changements de Smooth Opaline

La version française de [CHANGELOG.md](CHANGELOG.md), pour ceux qui ont le programme en français. Un point tient sur une seule ligne.

## 0.7.127

### Corrigé

- Les bulles qui restaient parfois soudées quand la souris quittait la barre se séparent à nouveau, même après un changement de contenu, un clic relâché hors de la barre ou un glisser-déposer.

## 0.7.126

### Corrigé

- Quand deux bulles voisines se touchent sur la barre horizontale, elles forment une seule surface de verre. Les contours, reflets et ombres suivent le bord extérieur jusqu'à ce que les bulles se séparent.

### Ajouté

- Smart Drop propose des actions dès le dépôt de fichiers sur la barre. Convertissez les fichiers par type, relancez les échecs, créez un ZIP ou partagez le lot avec Windows. Power Rename montre les nouveaux noms et bloque les conflits avant le renommage.
- Les espaces de travail mémorisent la disposition des fenêtres sur plusieurs écrans. Vous pouvez aussi rouvrir les applications reconnues. Si un écran manque, ses fenêtres reviennent sur l'écran principal.
- Les modes Jeu, Travail, Cinéma et Streaming adaptent les animations, la barre et les alertes d'Opaline. Activez-les à la main ou associez-les à une application.
- Chaque mode peut choisir une sortie audio, son volume et un micro. Focus Audio peut réduire les autres applications à 30 % de leur volume quand Discord, Teams, Zoom ou Skype utilisent le micro, même hors appel.
- Le mode confidentiel masque les titres, les aperçus et les alertes d'Opaline. La détection du partage est partielle. Avant un partage sensible, activez-le manuellement et vérifiez l'aperçu. Les notifications Windows et les autres applications restent visibles.
- La galerie propose sept sources, des filtres et des favoris. Steam Workshop et Coverr nécessitent vos propres clés. Associez un thème à un favori ou reprenez les couleurs du fond d'écran.
- Quatre styles rejoignent Liquid Glass. Les codes de thème conservent aussi le choix entre Soft Clay, Aurora, Obsidian, Cyberpunk et Liquid Glass.

## 0.7.125

### Ajouté

- Les fonds d'écran ont une barre de recherche. Une seule recherche interroge en même temps Wallhaven, la NASA, Bing et la collection libre du musée d'art de Cleveland, et montre tout dans une seule liste. Les mots courants peuvent être tapés en français.
- Ceux qui ont Wallpaper Engine retrouvent leurs fonds installés dans la même liste et dans un onglet à part. Un clic les fait afficher par Wallpaper Engine, qui démarre s'il le faut. Ceux classés pour adultes ou à partir de 13 ans sont laissés de côté.
- Nouveaux onglets « Tout » et « Peintures », un bouton « Au hasard », plus d'images en bas de la liste, et un nouveau fond chaque jour sur le sujet que vous avez cherché.
- Les fichiers se convertissent là où ils sont : par clic droit dans l'Explorateur (sous Windows 11, dans « Afficher plus d'options »), en les déposant sur le panneau, avec un bouton à côté des fichiers de la réserve, et depuis le menu de la barre. Le clic droit se coupe dans les réglages, page Extras.

### Modifié

- Les onglets « Photos » et « Ghibli » ne sont montrés qu'à ceux qui les ont choisis pour chaque jour.

## 0.7.124

### Ajouté

- La barre se comporte comme de l'eau. Quand les icônes grossissent, les îlots d'à côté se rapprochent, se rejoignent comme des gouttes, puis se séparent. L'îlot sous la souris gonfle un peu et touche ses voisins, et la surface se soulève là où est la souris.

### Corrigé

- Les icônes ne s'écartaient pas quand un bout de la barre touchait le bord de l'écran. Tout ce côté se resserre maintenant un peu, donc il y a de la place même sur une barre pleine.
- La vague reste exactement avec la souris. Avant, chaque mouvement la ralentissait et elle saccadait.

## 0.7.123

### Ajouté

- Les icônes de la barre bougent comme dans un dock. Celle sous la souris grossit, ses voisines s'écartent, et la barre s'allonge avec elles. *Paramètres → Extras → Icônes comme dans un dock* règle tout en un clic : jusqu'à deux fois plus grandes, avec un petit saut et les noms.
- Les aperçus des fenêtres sortent de leur icône et y retournent.
- Les icônes peuvent grossir jusqu'à 2,4 fois, contre 1,8 avant.

### Changé

- La vague suit la souris en douceur au lieu d'y rester collée, et les noms et aperçus ne touchent plus la plus grande icône.
- Les deux se coupent dans *Paramètres → Extras*. Rien ne bouge si Windows est réglé sans animations.

## 0.7.122

### Ajouté

- Partagez un thème avec un ami. *Copier*, dans la fenêtre des thèmes, met un code court dans le presse-papiers ; votre ami copie le message qui le contient et clique sur *Coller* au même endroit. Il n'y a que des couleurs et des nombres dedans, rien sur vous, et votre apparence d'avant revient en un clic.
- Il y a une version pour les ordinateurs à processeur ARM, comme ceux à Snapdragon X, et une seule commande installe Smooth Opaline avec Scoop.

## 0.7.121

### Corrigé

- Avec des fenêtres transparentes, une vidéo en plein écran laissait voir le fond d'écran à travers. Elle est maintenant opaque, et le verre revient quand on quitte le plein écran.

## 0.7.120

### Ajouté

- La molette sur l'aperçu d'une fenêtre de navigateur peut changer le son de cette fenêtre seulement. Windows ne sait pas le faire, il faut donc une petite extension fournie avec le programme : activez *Un volume pour chaque fenêtre du navigateur* dans Extras, puis ajoutez-la une seule fois dans Brave, Chrome ou Edge. La molette sur l'icône change toujours tout le navigateur, et sans l'extension rien ne change.
- L'extension règle seulement le volume. Elle n'envoie rien sur internet, et aucun titre ni adresse de page ne sort du navigateur.
- Elle s'entend avec le programme séparé Monolithe, à partir de sa version 1.42.1 : les onglets qu'il joue se règlent chez lui, tous les autres ici.

## 0.7.119

### Modifié

- Le volume s'affiche seulement dans la petite carte centrée au-dessus de la barre, même quand les aperçus d'une application sont ouverts. Les aperçus n'ont plus leur propre barre de volume ; elle revient si on désactive la carte dans Extras.

## 0.7.118

### Modifié

- Le volume s'affiche dans une petite carte centrée au-dessus de la barre, devant toutes les fenêtres. Il n'est plus montré deux fois quand les aperçus de l'application, qui ont déjà leur curseur, sont ouverts. On peut le remettre dans la pilule depuis Extras.

### Corrigé

- Apple Music et les autres applications dont le son vient d'un programme annexe suivent aussi la molette et ont leur barre de volume.
- Les aperçus de plusieurs fenêtres réduites ne montrent plus tous la même image de ce qui joue.

## 0.7.117

### Ajouté

- Tournez la molette sur l'icône d'une application dans la barre pour monter ou baisser son volume. Sur l'aperçu d'une fenêtre, seule cette fenêtre change, si le programme a un son séparé pour chacune ; les navigateurs n'en ont qu'un pour toutes leurs fenêtres. C'est activé dès maintenant, et cela se coupe dans Applications et fenêtres, « Molette sur une application ».

- Les icônes de la zone de notification épinglées à la barre se rangent à côté de la météo et de l'heure, au lieu d'être à part. Un interrupteur dans Îlots permet de les remettre séparément.

### Corrigé

- Les applications qui jouent sur une autre sortie que celle par défaut, comme un navigateur envoyé vers un casque, ont aussi leur barre de volume et suivent la molette.
- Avec des fenêtres transparentes, on pouvait soudain lire la fenêtre de derrière à travers celle de devant. Le verre entre les deux se remet maintenant en place tout de suite quand une autre fenêtre s'y glisse.
- Les volumes sont des nombres entiers.
- Les bulles des boutons de lecture sous les aperçus étaient coupées par les images. Elles ont disparu ; les symboles suffisent.

## 0.7.116

### Modifié

- Les paramètres se comportent comme une fenêtre. Cliquez dans une autre et ils passent derrière ; Alt+Tab, la barre ou un clic les ramène exactement comme ils étaient. Pareil pour les thèmes, les sons, les fonds d'écran et le convertisseur.
- Alt+Z ramène le panneau où vous étiez, par exemple les thèmes, et plus seulement les paramètres.

## 0.7.115

### Ajouté

- La lumière qui suit le pointeur sur le Liquid Glass a son propre interrupteur et sa propre intensité, dans Extras.
- Windhawk en un clic : s'il manque, Smooth le télécharge avec son mod pour l'Explorateur depuis les sites officiels, vérifie les deux et active le verre profond. Windows demande une seule autorisation.
- Les paramètres se rouvrent là où vous étiez : même page, même endroit, même recherche. Alt+Z les rappelle jusqu'à deux minutes après leur fermeture. Cela se désactive dans Raccourcis.

## 0.7.114

### Modifié

- La teinte Liquid Glass suit d'office votre couleur d'accentuation. Vous pouvez en choisir une autre ou la désactiver, et les réglages disent laquelle est choisie.
- La teinte se voit mieux, même à faible intensité.

### Corrigé

- Choisir une autre teinte change tout de suite la barre et les panneaux. Avant, rien ne bougeait tant qu'un autre réglage ne changeait pas.
- Les petites bulles au-dessus des boutons n'ont plus un bord de verre trop épais pour elles.

## 0.7.113

### Corrigé

- Couper le verre Windhawk ne fait plus planter les dossiers ouverts. L'Explorateur redémarre pour cela, en quelques secondes, et vos dossiers se rouvrent. Rien ne se passe tant qu'il copie des fichiers.

## 0.7.112

### Nouveau

- Ce fork s'appelle maintenant Smooth Opaline et a sa propre icône. Vos réglages et vos fichiers restent en place.
- Le Soundboard se joue au clavier, même en jeu ou en appel : Ctrl + Alt + F1 à F9 pour les neuf premiers sons, F10 pour tout arrêter. À activer dans Paramètres → Extras.
- Les sons se renomment, avec le crayon sur chacun d'eux.
- La traduction des nouveautés sur internet est maintenant un réglage, dans Paramètres → Extras.

### Corrigé

- Le bouton du verre Windhawk ne lance plus de script en administrateur. Un autre programme aurait pu remplacer ce script pendant que Windows demandait l'autorisation.
