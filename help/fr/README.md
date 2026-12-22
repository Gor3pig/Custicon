# Guide d’utilisation de Custicon

[English](../en/README.md) · **Français**

Custicon pose un pictogramme sur l’icône de dossier de votre thème, pour les dossiers de votre choix, et peut aussi
teinter le dossier lui-même. Ce guide décrit chaque étape.

<img src="../../data/screenshots/fr-main.png" alt="La fenêtre principale de Custicon" width="800">

## Sommaire

**Découvrir**
- [Premiers pas](#premiers-pas)
- [Choisir le pictogramme](#choisir-le-pictogramme)

**Utiliser**
- [Régler l’apparence](#régler-lapparence)
- [Appliquer et voir le résultat](#appliquer-et-voir-le-résultat)
- [Gérer ses dossiers](#gérer-ses-dossiers)
- [Plusieurs dossiers à la fois](#plusieurs-dossiers-à-la-fois)
- [Pastille de coin](#pastille-de-coin)
- [Sauvegarder et restaurer ses réglages](#sauvegarder-et-restaurer-ses-réglages)
- [Réparer des dossiers](#réparer-des-dossiers)
- [Retirer une icône](#retirer-une-icône)
- [Après un changement de thème](#après-un-changement-de-thème)

**Aller plus loin**
- [Aide, À propos et raccourcis clavier](#aide-à-propos-et-raccourcis-clavier)
- [Questions et réponses](#questions-et-réponses)

## Premiers pas

Au premier lancement, la fenêtre propose de choisir un dossier. Vous pouvez aussi utiliser
**Ajouter un dossier** en haut à gauche (Ctrl+O).

1. Choisissez le dossier à personnaliser. Il doit se trouver dans votre dossier personnel.
2. Le dossier apparaît dans la liste de gauche, avec l’icône de dossier de votre thème.
3. L’éditeur s’ouvre à droite. Le bouton **Appliquer** reste grisé tant qu’aucun pictogramme n’est choisi.

> [!NOTE]
> Choisir un dossier ne modifie rien. Rien n’est enregistré tant que vous n’avez pas appuyé sur **Appliquer**.

La fenêtre s’ouvre à une taille où tout est visible, adaptée à votre écran, et retient la taille que vous lui donnez (ainsi que son état maximisé).

## Choisir le pictogramme

Quatre possibilités, dans le groupe **Pictogramme** de l’éditeur : le bouton **Choisir…** ouvre la liste des pictogrammes, et la flèche à côté (**Autres sources**) propose un fichier ou des lettres. Dessous, **Suggestions** propose quelques pictogrammes
qui correspondent au nom du dossier (par exemple un appareil photo pour un dossier « Photos ») : un clic suffit à en choisir un.

### Une icône du système, ou d’un jeu fourni

**Choisir…** ouvre la liste des pictogrammes. La barre latérale passe d’une source à l’autre :

- **Thème d’icônes** : les pictogrammes de votre thème actif.
- **Phosphor** : 1 500 pictogrammes livrés avec Custicon (animaux, lieux, objets, symboles…).
- **Émoji** : environ 1 600 émoji monochromes (visages, animaux, nourriture, voyages, objets…). Ils se teintent comme n’importe quel pictogramme.
- **Marques** : plus de 3 400 logos (GitHub, Docker, Firefox…), pratiques pour les dossiers de projets. Les logos restent la propriété de leurs détenteurs.

<img src="../../data/screenshots/fr-picker.png" alt="Le choix du pictogramme dans le thème d’icônes" width="800">

<img src="../../data/screenshots/fr-phosphor.png" alt="Le choix du pictogramme dans le jeu Phosphor" width="800">

<img src="../../data/screenshots/fr-emoji.png" alt="Le choix d’un émoji" width="800">

<img src="../../data/screenshots/fr-brands.png" alt="Le choix d’un logo de marque" width="800">

- Tapez un mot dans le champ de recherche, en anglais ou en français. Les noms sont en anglais
  (par exemple `camera`, `music`, `folder`, `star`), mais Custicon connaît aussi des mots français
  (`maison`, `musique`, `étoile`, `photo`, `chat`, `voiture`…), sans tenir compte des accents ni des majuscules.
  La recherche reste en place quand vous changez de source, et fonctionne aussi dans vos pictogrammes récents et vos favoris.
- Le menu **Toutes** sous le champ de recherche restreint un jeu fourni à une catégorie (animaux, lieux, objets…).
- La barre latérale commence par les **Suggestions** pour le dossier, vos pictogrammes **Récents** et vos **Favoris**. L’étoile en bas ajoute ou retire le pictogramme sélectionné des favoris.
- Sur une fenêtre étroite, la flèche en haut à gauche revient à la liste des sources.
- Cliquez sur un pictogramme puis sur **Choisir**, ou double-cliquez dessus.
- Si le thème actif ne fournit pas l’icône demandée, Custicon utilise celle d’Adwaita.
- Un pictogramme d’un jeu fourni est indiqué avec le nom du jeu après son nom, par exemple « camera (Phosphor) ».
  Ces jeux sont livrés avec Custicon : ils ne dépendent pas de votre thème et restent disponibles après un changement de thème.
- Les émoji ont des noms français et anglais : « chat » et « cat » trouvent tous deux les chats. Phosphor et le thème d’icônes
  comprennent aussi des mots français courants.

### Un fichier

**Fichier SVG ou PNG…**, dans le menu à côté de **Choisir…**, permet de prendre votre propre image.

- **Teinter le pictogramme** applique la couleur choisie à l’image. Pour un SVG, les couleurs
  d’origine sont remplacées ; pour un PNG, seule la forme (la transparence) est conservée.
- Désactivez la teinte pour garder les couleurs d’origine de l’image.

### Des lettres ou des symboles

**Lettres ou symboles…**, dans le même menu, permet de taper 1 à 3 caractères (par exemple `Z`, `A1`, `é`) qui servent de pictogramme.
Ils sont dessinés en vectoriel et teintés comme n’importe quel pictogramme du thème. Un caractère que la police
ne sait pas dessiner est refusé avec un message. Choisir une icône ou un fichier efface le texte, et inversement.

### Vos propres jeux d’icônes

Utilisez vos icônes SVG comme un jeu, à côté de Phosphor, Émoji et Marques. Ouvrez le menu principal, choisissez **Gérer les jeux d’icônes…**, puis
**Ajouter un jeu depuis un dossier…**, choisissez un dossier de fichiers `.svg` et donnez un nom au jeu. Custicon contrôle chaque fichier, en garde une copie
dans ses données (vous pouvez ensuite déplacer ou supprimer le dossier d’origine) et indique combien d’icônes ont été ajoutées et combien ont été ignorées
(illisibles, trop grosses, ou deuxième fichier de même nom une fois simplifié). Le jeu a ensuite sa propre ligne dans la barre latérale du sélecteur, et ses icônes se cherchent par nom de fichier.

- Les icônes sont teintées comme celles de Phosphor : préférez des formes simples.
- Jusqu’à 8 jeux et 2 000 fichiers SVG par jeu ; un fichier peut peser jusqu’à 2 Mo.
- Cliquez sur un jeu pour voir ses icônes. **Ajouter des icônes…** ajoute plusieurs fichiers SVG d’un coup (un fichier de même nom qu’une icône existante la remplace, un fichier identique est ignoré),
  **Chercher dans ce jeu** réduit la liste, et la corbeille à côté d’une icône l’enlève après une confirmation (un jeu garde toujours au moins une icône).
- Ajouter un dossier sous un nom qui existe déjà remplace ce jeu ; les dossiers personnalisés avec lui sont alors signalés comme périmés, et **Régénérer** les met à jour.
- **Retirer le jeu**, en bas de la page du jeu, le supprime sans jamais changer les dossiers déjà personnalisés : Custicon garde une copie des icônes qu’ils utilisent.
- Custicon ne vérifie pas la licence de vos icônes : assurez-vous d’avoir le droit de les utiliser. Un fichier de sauvegarde ne contient jamais d’images : sur un autre ordinateur, ajoutez d’abord le jeu avant de restaurer.

## Régler l’apparence

La colonne de gauche de l’éditeur montre l’aperçu, à quatre tailles, avec l’icône de dossier de votre thème actif.
La colonne de droite règle le rendu.

<img src="../../data/screenshots/fr-tint.png" alt="Un dossier teinté en orange avec son pictogramme" width="800">

- **Teinte du dossier** : une rangée de pastilles.
  - La pastille barrée (**Aucune**) : le dossier garde la couleur de votre thème d’icônes.
  - **Accent du système** : le dossier prend la couleur d’accent choisie dans les paramètres de GNOME.
  - Les neuf couleurs de la palette (bleu, sarcelle, vert, jaune, orange, rouge, rose, violet, ardoise).
  - La dernière pastille, un rond arc-en-ciel (**Personnalisée**), ouvre un sélecteur de couleur puis affiche la couleur choisie en son centre.

  Le relief du dossier (ses zones claires et sombres) est conservé, et le fichier du thème n’est jamais modifié.
  Un gris, un blanc ou un noir donne un dossier désaturé plutôt qu’une couleur franche.
- **Couleur du pictogramme** : la même rangée de pastilles.
  - **Automatique** (première pastille) : Custicon prend la couleur de la face du dossier, teinte comprise, et en déduit une couleur
    plus foncée, comme le font les dossiers Documents ou Musique.
  - **Accent du système** : la couleur d’accent choisie dans les paramètres de GNOME. Quand vous la changez,
    un bandeau propose de régénérer les icônes qui la suivent.
  - La palette et la pastille personnalisée fonctionnent comme pour la teinte du dossier.
- **Taille** : de 20 % à 300 % de la taille d’origine.
- **Horizontal** et **Vertical** : la position, de -50 % à +50 %, depuis le centre de la face du dossier.
- **Rétablir les valeurs par défaut**, dans le menu en haut à droite du dossier (**Menu du dossier**), remet l’absence de teinte, la couleur automatique, la taille et la position d’origine.

Les curseurs avancent par pas de 0,5 % (flèches du clavier ; Page précédente et Page suivante par pas de 5 %). Vous pouvez aussi
saisir une valeur dans le champ à côté de chaque curseur (taille, position, taille de la pastille) : une valeur hors des limites
est ramenée à la limite la plus proche.

Vous pouvez aussi agir directement sur l’aperçu : **faites glisser le pictogramme** pour le déplacer et **utilisez la molette** au-dessus pour le redimensionner.
Les curseurs suivent. Sur une fenêtre étroite, les deux colonnes s’empilent, **Appliquer** passe en bas et l’éditeur
défile. Sur une grande fenêtre, l’aperçu est dessiné plus grand.

### Styles nommés

Le bouton **Styles** (sous l’aperçu) enregistre l’apparence actuelle sous un nom
(teinte du dossier, couleur, teinte du pictogramme, taille et positions, jamais le pictogramme). Un clic sur un style
l’applique au dossier en cours ; l’icône de corbeille le supprime. Les styles peuvent être échangés entre machines avec
**Exporter les styles…** et **Importer des styles…** dans le menu principal : un style importé remplace celui du même nom,
et les entrées non valides sont ignorées avec un décompte.

### Réglages retenus pour les prochains dossiers

À chaque **Appliquer**, Custicon retient l’apparence choisie : teinte du dossier, couleur (automatique ou non),
teinte, taille et positions. Le prochain dossier que vous ajoutez démarre avec ces réglages, que vous pouvez
modifier librement. Le pictogramme n’est jamais retenu, et les dossiers déjà personnalisés ne changent pas.
**Rétablir les valeurs par défaut** revient toujours aux valeurs d’origine de Custicon.

## Appliquer et voir le résultat

Appuyez sur **Appliquer**, en haut à droite. Un message confirme l’opération.

Les réglages pas encore appliqués sont gardés tant que la fenêtre est ouverte, même si vous passez à un autre dossier : un point
bleu marque le dossier dans la liste. **Annuler** rend au dossier ses réglages enregistrés, ou retire de la liste un dossier que
vous venez d’ajouter. Si des réglages sont encore en attente à la fermeture de la fenêtre, Custicon pose la question avant de les perdre.

> [!IMPORTANT]
> **La plupart des gestionnaires de fichiers n’actualisent pas leurs icônes tout seuls.** Appuyez sur **F5** dans la fenêtre de votre gestionnaire
> de fichiers (Nautilus, Nemo, Caja, Dolphin...) pour voir le changement. Le même geste est nécessaire après un retrait ou une régénération.

## Gérer ses dossiers

La liste de gauche montre tous les dossiers personnalisés et ceux que vous venez d’ajouter, par ordre alphabétique. Chaque dossier peut
afficher une alerte :

<img src="../../data/screenshots/fr-states.png" alt="Des dossiers dans un état particulier" width="800">

| Alerte | Signification | Que faire |
|---|---|---|
| Dossier introuvable | Le dossier a été supprimé, renommé ou déplacé. | **Retrouver le dossier…** (choisissez son nouvel emplacement) ou **Oublier ce dossier**. |
| Icône modifiée en dehors de Custicon | Vous avez choisi une autre icône avec votre gestionnaire de fichiers. Custicon n’y touche plus. | **Reprendre l’icône Custicon**, ou **Oublier ce dossier**. |
| Fichier d’icône manquant | L’image générée a disparu. | **Régénérer l’icône**. |
| Métadonnées illisibles | Les métadonnées du dossier ne peuvent pas être lues. | Réessayer ou oublier le dossier. |

Quand la fenêtre redevient active, la liste se met à jour. Vos réglages en cours ne sont pas perdus.

### Chercher dans la liste

La loupe en haut de la liste (ou Ctrl+F) ouvre un champ de recherche : il filtre les dossiers par nom ou par chemin,
sans tenir compte des accents ni des majuscules.

### Ouvrir un dossier depuis votre gestionnaire de fichiers

Clic droit sur un dossier dans votre gestionnaire de fichiers, puis **Ouvrir avec Custicon**. Vous pouvez aussi glisser un dossier sur la fenêtre,
ou lancer `flatpak run io.github.gor3pig.Custicon /chemin/du/dossier`. Plusieurs dossiers s’ouvrent en lot (voir plus bas),
et un fichier est refusé. Si Custicon tourne déjà, la même fenêtre est réutilisée.

### Liens symboliques vers des dossiers

Un lien vers un dossier, par exemple sur votre bureau, peut avoir sa propre icône. Avec GNOME, Cinnamon et MATE, l’icône est posée sur le
lien lui-même : le dossier vers lequel il pointe garde la sienne, et chacun peut avoir un aspect différent. Avec KDE Plasma et LXQt,
l’icône est conservée dans le fichier `.directory` du vrai dossier, donc le lien, sa cible et tout autre lien vers ce dossier partagent la même icône. Un lien cassé ne
peut pas être personnalisé.

### Plusieurs dossiers à la fois

Deux façons de donner le même pictogramme et le même aspect à plusieurs dossiers :

- **Ajouter un dossier** permet de choisir plusieurs dossiers d’un coup, et glisser plusieurs dossiers sur la fenêtre
  ou les ouvrir depuis votre gestionnaire de fichiers fait de même.
- Le bouton à la coche, en haut de la liste, active un **mode sélection** : cochez les dossiers voulus
  (un clic sur une ligne la coche), y compris des dossiers déjà personnalisés.

<img src="../../data/screenshots/fr-choosing.png" alt="Des dossiers cochés en mode sélection" width="800">

À partir de deux dossiers, l’éditeur affiche « 3 dossiers » et le bouton **Appliquer à 3 dossiers**. Choisissez le pictogramme
et l’apparence comme d’habitude, puis appliquez : chaque dossier les reçoit, à la place de son icône précédente. Si certains échouent,
les autres sont quand même faits et un compte rendu liste les échecs. Quittez le mode sélection avec **Annuler** ou la touche Échap. Sur une fenêtre étroite, cochez les dossiers puis appuyez sur **Régler 3 dossiers**.
Pour retirer les icônes de plusieurs dossiers d’un coup, cochez-les en mode sélection, puis choisissez **Retirer 3 icônes…** dans le menu en haut à droite : une confirmation est demandée, puis une notification propose **Annuler** pour tout le lot.

## Pastille de coin

Une pastille est un petit rond de couleur avec son propre pictogramme, placé dans un coin du dossier, à côté du
pictogramme central. Elle sert à marquer un état (un cadenas, une coche, une étoile) sans cacher le pictogramme principal.

<img src="../../data/screenshots/fr-badge.png" alt="Les réglages de la pastille de coin" width="800">

Activez **Pastille de coin** à la fin des réglages. Les réglages apparaissent :
- **Pictogramme de la pastille** : **Choisir…** ouvre le même sélecteur que pour le pictogramme principal (une coche est proposée d’abord).
- **Coin** : l’un des quatre coins, en bas à droite par défaut.
- **Couleur du rond** : la palette des pictogrammes, ou votre propre couleur.
- **Taille de la pastille** : de 15 % à 50 % de la largeur du dossier, 30 % par défaut.

Pour ne poser qu’une pastille sur un dossier, cliquez sur le bouton d’effacement à côté du pictogramme central : la pastille reste seule sur l’icône du dossier. **Appliquer** reste disponible tant qu’une pastille ou un pictogramme central est défini.

L’aperçu montre la pastille tout de suite. Elle est enregistrée avec le dossier, suit les régénérations, s’applique à tous les dossiers
d’une sélection, et ne fait pas partie des réglages gardés pour les prochains dossiers. Désactivez l’interrupteur pour la retirer :
vos choix restent dans l’éditeur si vous le réactivez.

## Sauvegarder et restaurer ses réglages

**Sauvegarder les réglages…** (menu principal) écrit un fichier unique avec tout ce que Custicon connaît : les dossiers personnalisés avec leurs
réglages, les styles nommés, l’apparence mémorisée et vos pictogrammes récents et favoris. Le fichier ne contient que des chemins
et des réglages, jamais d’images, et une fenêtre vous dit ce qu’il contient.

**Restaurer les réglages…** relit un tel fichier, par exemple après une réinstallation ou sur un nouvel ordinateur. Après une confirmation,
chaque icône est régénérée avec les réglages du fichier. Un compte rendu indique ce qui s’est passé :
- les dossiers qui n’existent plus sont ignorés ;
- un dossier dont l’icône a été changée en dehors de Custicon est laissé tel quel ;
- un fichier de pictogramme disparu est signalé, sans arrêter les autres ;
- vos styles et favoris actuels sont conservés et complétés, et votre apparence mémorisée n’est pas écrasée.

Restaurer deux fois donne le même résultat. Appuyez ensuite sur F5 dans votre gestionnaire de fichiers.

## Réparer des dossiers

Quand des dossiers demandent une vérification (dossier déplacé ou supprimé, fichier d’icône manquant, icône changée avec votre
gestionnaire de fichiers), un bandeau **N dossiers à vérifier** apparaît en haut de la fenêtre. **Réparer…** ouvre une liste avec une case par problème :

- **Fichier d’icône manquant** : *Régénérer l’icône*, cochée d’office car sans risque.
- **Icône changée hors Custicon** : *Reprendre l’icône Custicon*, non cochée : elle remplace l’icône que vous avez choisie vous-même (celle-ci est
  conservée et rendue si vous retirez plus tard l’icône Custicon).
- **Dossier introuvable** : *Oublier ce dossier*, non cochée. Pour retrouver un dossier déplacé, sélectionnez-le dans la liste puis **Retrouver le dossier…**.

Rien n’est modifié avant de cliquer sur **Réparer**, et seuls les dossiers cochés sont touchés. Le bandeau disparaît quand il n’y a plus rien à vérifier.

## Retirer une icône

**Retirer l’icône**, dans le menu en haut à droite du dossier, agit tout de suite. Le dossier retrouve l’icône qu’il avait avant Custicon :
aucune icône personnalisée, ou celle que vous aviez choisie vous-même dans votre gestionnaire de fichiers.
Le contenu du dossier n’est jamais touché.

Juste après un retrait, une notification propose **Annuler** et reste affichée jusqu’à ce que vous la fermiez : l’icône est rétablie avec
ses réglages, même si le fichier du pictogramme a disparu entre-temps.

**Retirer toutes les icônes…** (menu principal) fait la même chose pour tous les dossiers, après confirmation, et affiche
un compte rendu. C’est la bonne précaution avant de désinstaller Custicon avec suppression des données.

**Oublier ce dossier…** (dans le même menu, pour un dossier introuvable ou dont vous avez changé l’icône) arrête simplement
le suivi après confirmation, sans modifier l’icône actuelle.

## Après un changement de thème

Quand vous changez de thème d’icônes, les icônes déjà posées gardent l’ancien dossier. Un bandeau « Certaines icônes
ne correspondent plus à votre thème d’icônes ou à votre couleur d’accent » propose alors de les régénérer en un clic.
**Régénérer toutes les icônes** (menu principal, ou Ctrl+R) les recalcule avec le nouveau thème,
en gardant vos réglages, y compris la teinte du dossier. Une barre montre l’avancement, et la fenêtre reste utilisable. Un message indique ensuite combien d’icônes
ont été mises à jour ; si certaines ont été ignorées ou sont introuvables, un compte rendu les liste.
Les dossiers dont vous avez changé l’icône en dehors de Custicon sont ignorés.

Appuyez ensuite sur F5 dans votre gestionnaire de fichiers.

## Aide, À propos et raccourcis clavier

En haut du menu principal, trois pastilles rondes choisissent l’apparence de Custicon : **Système** (par défaut : Custicon suit
votre bureau), **Clair** ou **Sombre**. Le choix est conservé d’un lancement à l’autre.

Le menu principal contient **Raccourcis clavier**, **Aide** (touche F1), qui ouvre ce guide dans la langue de votre bureau (français ou anglais),
et **À propos de Custicon**. La boîte « À propos » montre la version, les nouveautés de cette version (**Quoi de neuf**),
les liens d’assistance et de signalement d’un problème, les crédits et les licences, dont celle du jeu Phosphor.

| Raccourci | Action |
|---|---|
| Ctrl+O | Ajouter un dossier |
| Ctrl+R | Régénérer toutes les icônes |
| Ctrl+F | Chercher dans la liste des dossiers |
| F1 | Ouvrir l’aide |
| Ctrl+Q | Quitter |

## Questions et réponses

**Pourquoi dois-je appuyer sur F5 ?**
Les gestionnaires de fichiers lisent les icônes personnalisées à l’ouverture d’un dossier et ne surveillent pas leurs changements.
F5 recharge le contenu de la fenêtre.

**L’icône du dossier n’est pas celle de mon thème.**
Custicon utilise l’icône `folder` de votre thème actif, en suivant l’héritage entre thèmes.
Si votre thème ne fournit qu’un PNG, le résultat est en bitmap et peut paraître moins net à grande taille.

**La teinte du dossier ne donne pas exactement la couleur choisie.**
La teinte remplace la couleur du dossier en gardant son relief : les zones claires restent claires et les sombres restent
sombres. La couleur obtenue est donc proche de celle choisie, sans lui être identique. Un thème dont le dossier est très clair
ou très sombre donne un résultat plus pâle ou plus foncé.

**Comment sauvegarder mes réglages ou les copier sur une autre machine ?**
Les styles s’exportent depuis le menu principal. La liste des dossiers et les images générées sont dans
`~/.var/app/io.github.gor3pig.Custicon/data/custicon/` ; les chemins de dossiers étant propres à chaque machine,
la liste n’est pas faite pour être copiée telle quelle.

**Une lettre ou un symbole est refusé ?**
La police de Custicon ne sait pas dessiner ce caractère (les emoji en couleur ne sont pas pris en charge).
Essayez une lettre, un chiffre ou un symbole courant.

**Où sont rangées les images générées ?**
Dans l’espace de données de l’application (`~/.var/app/io.github.gor3pig.Custicon/data/custicon/`).
Une désinstallation avec suppression des données les efface : retirez d’abord les icônes.

**Comment Custicon se met-il à jour ?**
Si vous l’avez installé depuis `custicon.flatpakref`, l’application Logiciels propose chaque nouvelle version, ou lancez `flatpak update` ; les mises à jour sont signées.
Une copie installée depuis le fichier `.flatpak` d’une release ne se met pas à jour toute seule : désinstallez-la (`flatpak uninstall io.github.gor3pig.Custicon`)
puis installez-la de nouveau depuis le fichier `.flatpakref`, en gardant vos styles et vos dossiers personnalisés tant que vous n’ajoutez pas `--delete-data`.
Les commandes d’installation sont dans le [README](../../README.fr.md#installation).

**Pourquoi Custicon demande-t-il l’accès à mon dossier personnel ?**
Pour que votre gestionnaire de fichiers voie l’icône, Custicon doit connaître le vrai chemin du dossier. Il demande l’accès au
dossier personnel (en lecture et écriture, car la forme en lecture seule ne fonctionnait pas partout, par exemple sur openSUSE Tumbleweed).
Custicon ne modifie jamais le contenu de vos dossiers. Avec GNOME, Cinnamon et MATE, l’icône est enregistrée par le service GVfs de votre session, hors du bac à sable. Avec KDE Plasma (Dolphin) et LXQt (PCManFM-Qt), elle est enregistrée dans un petit fichier caché `.directory` placé dans le dossier, que Custicon supprime quand vous retirez l’icône. Custicon n’a aucun accès au réseau. Le magasin d’applications signale cette permission, car elle concerne tous vos fichiers.

**Custicon indique qu’il ne voit pas mon dossier personnel.**
L’accès a été retiré ou n’a pas été accordé. Autorisez-le dans les Paramètres (Applications, puis Custicon),
dans Flatseal (**Tous les fichiers de l’utilisateur**), ou lancez dans un terminal :

```sh
flatpak override --user --filesystem=home io.github.gor3pig.Custicon
```

puis relancez Custicon. Cela convient aussi à une installation pour tous les utilisateurs (une surcharge de l’utilisateur s’y applique).
Si le message revient, une surcharge de permissions retire peut-être l’accès : `flatpak override --user --show io.github.gor3pig.Custicon`
(et `flatpak override --show io.github.gor3pig.Custicon` pour la surcharge système) les affiche, et
`flatpak override --user --reset io.github.gor3pig.Custicon` supprime celles de votre utilisateur.
La commande `flatpak run --command=cat io.github.gor3pig.Custicon /.flatpak-info` montre ce que l’application voit réellement.

**L’interface est lente.**
Custicon demande l’accès au GPU (`--device=dri`) pour que l’interface soit dessinée par la carte graphique. Si une surcharge de permissions le retire,
l’interface retombe sur un dessin logiciel et devient poussive : vérifiez avec `flatpak override --user --show io.github.gor3pig.Custicon` et
rétablissez-le avec `flatpak override --user --device=dri io.github.gor3pig.Custicon`.

**Qu’est-ce qui change avec KDE Plasma ou LXQt ?**
L’icône est enregistrée dans un petit fichier caché `.directory` placé dans le dossier : elle suit donc le dossier quand vous le copiez, le déplacez ou le synchronisez, et elle apparaît dans des outils comme Git. Retirez les icônes dans Custicon avant de déplacer un dossier ailleurs, et avant de désinstaller Custicon avec suppression des données. Dolphin met l’icône à jour tout seul quand vous l’appliquez ou la retirez. Le dossier est dessiné par votre gestionnaire de fichiers : avec une ancienne version de Qt (Plasma 5), un dossier teinté peut différer de l’aperçu. Sur les autres bureaux (Hyprland, sway...), Custicon lit le gestionnaire de dossiers par défaut de votre session (`mimeapps.list`) pour savoir s’il s’agit de Dolphin ou de PCManFM-Qt. Ce mode a été vérifié avec les vrais gestionnaires de fichiers, pas encore sur toutes les versions de Plasma.

**Pourquoi ne peut-on choisir que les dossiers du dossier personnel ?**
Pour que votre gestionnaire de fichiers voie l’icône, Custicon doit écrire sur le vrai chemin du dossier. Les disques
externes ne sont pas pris en charge dans cette version.

**Mon dossier est choisi mais l’icône n’apparaît pas dans le gestionnaire de fichiers.**
Appuyez sur F5. Si rien ne change, regardez si le dossier affiche une alerte dans la liste de Custicon.
