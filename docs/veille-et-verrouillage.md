# Veille Opaline et fond de l’écran verrouillé Windows

Smooth Opaline 0.7.129 · [Nouveautés](../.github/fork/CHANGELOG.fr.md)

## Choix et accès

Dans la galerie de fonds, ouvrez « Veille et verrou ». Choisissez la veille Opaline ou le fond de l’écran verrouillé Windows. Chaque destination conserve sa propre composition. Le fond de votre bureau reste inchangé.

## Compositions et sources

L’éditeur propose une, deux, trois ou quatre images fixes. Deux images se partagent la largeur en paysage et la hauteur en portrait ; trois images occupent une moitié entière et deux zones dans l’autre ; quatre images forment une grille 2 × 2. Chaque emplacement dispose de son propre zoom, de sa position et du rognage des quatre bords. Un voile de lisibilité couvre l’ensemble. L’aperçu peut être affiché en 16:9, portrait 9:16 ou ultralarge 21:9. Un emplacement absent reste noir dans l’aperçu ; tous les emplacements actifs doivent être valides pour enregistrer une composition complète ou exporter un PNG.

Les photos fixes peuvent venir de la galerie ou d’un fichier local. L’import local crée une copie PNG privée et ne conserve pas le chemin d’origine dans le profil. Pour un élément animé d’une collection, le sélecteur n’accepte que sa vignette fixe déjà disponible et l’importe comme image ; il refuse l’élément sans vignette. Ce parcours ne lit pas la vidéo ou l’animation. Les sources distantes déjà mises en cache et les copies locales restent utilisables hors ligne. Une source absente ou corrompue bloque l’enregistrement du brouillon ; l’éditeur garde le dernier aperçu valide sans remplacer la composition enregistrée. L’export PNG lit seulement le cache.

« Enregistrer » conserve la destination après un aperçu valide. « Rouvrir » recharge la version enregistrée, « Annuler » abandonne le brouillon et « Réinitialiser cette destination » vide le brouillon jusqu’au prochain enregistrement. L’aperçu de la veille peut afficher l’heure, la date et, sur option, le numéro de semaine ISO. Celui de Win+L simule les zones Windows ; l’image exportée ne contient ni heure ni contrôles.

## Veille Opaline

La composition initiale peut être suivie de **24 compositions complètes** au maximum. L’éditeur permet de les sélectionner, ajouter, déplacer et retirer. La rotation suit l’ordre de la liste ou un ordre aléatoire, avec arrêt ou intervalle de 1, 5, 15, 30 ou 60 minutes. Le réglage « Animation douce » déplace légèrement l’image fixe ; il n’active pas la lecture d’une vidéo. Heure, date, semaine ISO, rotation, aléatoire et mouvement se règlent séparément. La veille est désactivée par défaut ; « Activer la veille Opaline » exige un aperçu valide et déclenche son affichage après cinq minutes d’inactivité. La désactivation conserve les compositions.

La veille est une fenêtre locale d’Opaline sur les écrans admissibles. Chaque image conserve un cadrage général et peut mémoriser un cadrage facultatif pour chacun de 16 écrans au maximum ; un écran sans réglage propre hérite du cadrage général. Dans l’éditeur de veille, sélectionner d’abord l’emplacement de l’image, puis utiliser « Cadrage : tous les écrans » pour choisir l’écran à ajuster. Le zoom, la position et le rognage s’appliquent alors à cet écran seulement. « Cadrage commun » efface sa surcharge et rétablit le cadrage général pour cette image. La source, la disposition et le voile restent communs ; Win+L conserve le cadrage général. La veille résout les clés stables des écrans pour la composition initiale et les suivantes. Le code suspend son affichage pendant une session verrouillée, un partage d’écran, un jeu ou une application plein écran, ainsi que dans plusieurs situations sensibles (mode privé, micro ou caméra en cours, lecture suivie). Le mouvement est aussi coupé sur batterie ou quand les effets sont réduits. Les images de rotation sont lues dans le cache ; une composition indisponible est écartée. La veille ne remplace ni la mise en veille de Windows, ni son verrouillage, ni l’authentification.

## Fond Win+L

« Exporter PNG Win+L » produit une image fixe opaque à partir d’une composition complète et des sources en cache. Le fichier peut être ouvert pour une application manuelle. « Appliquer le PNG au fond Win+L » tente une application **ponctuelle** : le code vérifie `UserProfilePersonalizationSettings.IsSupported`, puis le résultat de `TrySetLockScreenImageAsync`. Si Windows refuse ou ne prend pas cette voie en charge, le PNG reste disponible et un bouton ouvre les réglages de verrouillage Windows. Le retour au fond précédent est manuel ; Opaline ne mémorise pas ce fond ni ne le restaure automatiquement. Même si l’API confirme l’application, le rendu réel doit être vérifié sur l’écran verrouillé. Windows conserve son horloge, sa connexion et ses contrôles natifs.

## Contrôles acquis et essais restants

Le code contient des tests pour le cadrage des dispositions, les dimensions impaires, les emplacements absents, le voile, le refus d’export incomplet, les profils et la liste bornée. Huit PNG des compositions à trois et quatre images ont été relus pixel par pixel en paysage, portrait, ultralarge et 513 × 321. Les cadrages indépendants par écran ont été confirmés après relecture du profil. L’ouverture et la fermeture sur un bureau isolé ont été confirmées, et 48 rendus FR/EN n’ont montré aucun diagnostic. Un succès isolé de `isolated_desktop_offline_rotation` a confirmé l’inactivité simulée, le saut d’une image manquante avec préservation des pixels précédents, l’affichage de la troisième image et le réveil sur les trois écrans. Ces contrôles ne valident pas le parcours sur le bureau actif de l’utilisateur ni un vrai verrouillage Windows.

Sur votre matériel, vérifiez le réveil, la rotation, le cadrage de chaque écran et la suspension en jeu ou sur batterie. Après application d’un fond Win+L, vérifiez le rendu au prochain verrouillage. La veille utilise des images fixes. Pour une vidéo, seule sa vignette peut être affichée quand elle existe.

Références Windows : [API `UserProfilePersonalizationSettings`](https://learn.microsoft.com/en-us/uwp/api/windows.system.userprofile.userprofilepersonalizationsettings) et [personnalisation de l’écran de verrouillage](https://support.microsoft.com/fr-fr/windows/experience/personalization/customize-the-lock-screen-in-windows).
