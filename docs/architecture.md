# Architecture de Custicon

Ce document décrit comment Custicon fonctionne et pourquoi il est organisé ainsi. Il s’adresse à qui
veut comprendre, maintenir ou empaqueter le projet.

## Principe

Pour personnaliser l’icône d’un dossier, Custicon :

1. retrouve le **fichier réel** de l’icône `folder` du thème d’icônes actif, héritage entre thèmes compris ;
2. compose un **SVG autonome** qui contient ce dossier et, par-dessus, un pictogramme centré sur sa face ;
3. range ce SVG dans l’espace de données de l’application, sous un nom tiré de son contenu ;
4. enregistre son adresse par l’un des deux **moteurs**, choisi automatiquement selon le bureau :
   l’attribut `metadata::custom-icon` du dossier (GVfs : Nautilus, Nemo, Caja), ou la clé `Icon=` d’un petit
   fichier caché `.directory` placé dans le dossier (KDE Plasma avec Dolphin, LXQt avec PCManFM-Qt).

Avec GVfs, aucun fichier n’est ajouté ni modifié dans le dossier lui-même. Avec `.directory`, Custicon édite
seulement la ligne `Icon=` de la section `[Desktop Entry]` (le reste du fichier est conservé octet pour octet),
écrit de façon atomique, relit pour vérifier, et supprime le fichier au retrait s’il l’avait créé.

## Organisation du code

Custicon est écrit en Rust, avec GTK4 et Libadwaita (`gtk4-rs`). Le code est dans `src/` et forme une seule bibliothèque, plus un
petit programme (`main.rs`). Le dossier `src/custicon/` ne contient que les jeux de pictogrammes. La logique ne dépend de GTK que pour
la résolution des thèmes et l’interface. Le code n’a ni `unwrap` ni `expect`, et les règles de `Cargo.toml` les refusent. Deux modules seulement ont un bloc `unsafe`, pour appeler une fonction C que les bibliothèques Rust ne proposent pas : `metadata.rs` et `i18n.rs`.

| Module | Rôle |
|---|---|
| `themes.rs`, `portal.rs`, `inifile.rs` | Résolution des icônes avec `Gtk.IconTheme`, lecture du thème actif et de la couleur d’accent par le portail de réglages ou les fichiers de configuration, recherche de pictogrammes. |
| `textglyph.rs` | Conversion de 1 à 3 caractères en tracé SVG (Pango et cairo), pour les pictogrammes en lettres. |
| `keywords.rs`, `textutil.rs` | Dictionnaires hors ligne mots français vers fragments de noms (thème et jeu Phosphor), et normalisation sans accents ni casse. |
| `iconsets.rs`, `customsets.rs` | Registre des jeux de pictogrammes livrés (noms préfixés `phosphor:`, `emoji:`, `brand:`), chacun avec son index (étiquettes, catégories, noms français) et sa licence, et jeux personnels. |
| `suggestions.rs` | Suggestions de pictogrammes d’après les mots du nom du dossier, réparties entre les jeux. |
| `render.rs` | Rendu des SVG et des PNG avec librsvg et cairo. |
| `color.rs` | Couleur de la face du dossier et teinte automatique plus foncée. |
| `compose.rs`, `css.rs` | Assemblage du SVG final, recoloration du pictogramme, teinte du dossier, nettoyage des fichiers fournis. |
| `xmldecl.rs`, `xmllimits.rs`, `xmltree.rs` | Lecture des documents SVG : encodages, limites (entités, attributs, éléments, profondeur), arbre modifiable. |
| `metadata.rs` | Lecture, écriture et suppression de `metadata::custom-icon` (moteur GVfs), avec relecture. |
| `dotdirectory.rs` | Moteur `.directory` : édition ligne à ligne de `Icon=`, écriture atomique, refus des liens symboliques et des fichiers trop gros, relecture. |
| `environment.rs` | Détection du bureau (`XDG_CURRENT_DESKTOP`, sonde du portail KDE en repli) et choix du moteur ; bureau inconnu = gestionnaire par défaut lu dans `mimeapps.list` (Dolphin, PCManFM-Qt : `.directory`), sinon GVfs ; bureau mixte = GVfs ; bureaux non pris en charge. Adaptation au bac à sable Flatpak et détection de l’accès au dossier personnel. |
| `atomic.rs` | Écritures atomiques, verrou entre plusieurs programmes, nettoyage des fichiers temporaires abandonnés. |
| `store.rs`, `registry.rs` | Registre JSON, images générées rangées par empreinte du contenu, copies des pictogrammes. |
| `preferences.rs`, `library.rs`, `backup.rs` | Apparence mémorisée (`defaults.json`), styles (`styles.json`), pictogrammes récents et favoris (`picker.json`), exports et sauvegardes. |
| `service.rs`, `reports.rs` | Appliquer (un dossier ou plusieurs avec `apply_many`, qui continue après un échec et rend un compte rendu), réinitialiser, annuler un retrait, retrouver un dossier déplacé, régénérer, réparer, nettoyer. Seul point d’entrée de l’interface. |
| `aboutinfo.rs`, `i18n.rs` | Notes de version lues dans la metainfo et adresse du guide selon la langue ; traductions. |
| `ui/` | Fenêtre (liste, mode sélection, lot de dossiers, réglages en attente par dossier), barre du dossier (`window/folderbar.rs` : Appliquer, Annuler, menu), éditeur en deux colonnes (aperçu manipulable à la souris), palette de pastilles, sélecteur de pictogramme (barre des sources et `Gtk.GridView`), jeux personnels (une page par jeu), boîte « À propos » et logique de présentation. |
| `app.rs`, `capture.rs` | Application, et mode capture d’écran (fonction `capture`, absente du paquet). |

L’outil `build-aux/tools/` prépare les données du dépôt :

- `cargo run --manifest-path build-aux/tools/Cargo.toml -- icon-sets` refait les trois jeux livrés depuis leurs dépôts d’origine,
  épinglés sur un commit et une empreinte du contenu ;
- `cargo run --manifest-path build-aux/tools/Cargo.toml -- cargo-sources` met `build-aux/cargo-sources.json` à jour depuis `Cargo.lock`.

## Fidélité au thème

L’icône de base doit être celle du thème actif, quel qu’il soit. Custicon demande à `Gtk.IconTheme`
le fichier de l’icône `folder`, avec la même logique que Nautilus. Dans un bac à sable Flatpak, GTK
choisirait par défaut les icônes du **runtime** (par exemple une copie d’Adwaita parfois différente de
celle du système). Custicon restreint donc le chemin de recherche aux thèmes de l’hôte
(`/run/host/share/icons` et `/run/host/user-share/icons`).

Le nom du thème actif est lu par le portail `org.freedesktop.portal.Settings` : dans un bac à sable,
`Gio.Settings` peut renvoyer une valeur périmée.

## Composition

Le SVG produit incorpore le dossier du thème, plus un groupe transformé qui place le pictogramme sur la face
du dossier. Le pictogramme SVG est inséré comme un document séparé (image imbriquée) : ses identifiants et ses
feuilles de style ne peuvent donc ni entrer en collision avec ceux du dossier ni les modifier. Le résultat reste
vectoriel. Si le thème ne fournit qu’un PNG, celui-ci est incorporé dans l’enveloppe SVG.

La **teinte du dossier** est un filtre SVG appliqué à un groupe qui enveloppe les éléments du dossier : une couleur
unie fusionnée en mode « couleur » (teinte et saturation de la couleur choisie, luminosité du dossier) puis découpée par la
forme du dossier. Le relief du dossier est donc conservé, quel que soit le thème, et le fichier du thème n’est jamais modifié.

La couleur automatique est déduite d’un rendu du dossier : échantillon au centre de la face, puis luminosité
× 0,74 et saturation × 1,12 (valeurs mesurées sur le couple face et pictogramme d’Adwaita).

Les fichiers SVG fournis par l’utilisateur sont nettoyés : scripts, objets étrangers et références
externes sont retirés, et la taille est limitée à 5 Mo.

## Stockage et réversibilité

- Les images générées portent le nom de l’empreinte de leur contenu. Changer l’icône d’un dossier
  change donc l’adresse enregistrée, ce qui force Nautilus à la relire. Une image partagée par plusieurs dossiers
  n’est supprimée que lorsqu’aucun dossier ne la référence plus.
- Le registre (`registry.json`) mémorise, pour chaque dossier, ses réglages, l’empreinte courante et la
  **valeur précédente** de `metadata::custom-icon`. Il est écrit de façon atomique et doublé d’une sauvegarde.
- Retirer une icône rétablit la valeur précédente, ou supprime l’attribut s’il n’y en avait pas.
  Si l’utilisateur a changé l’icône depuis Nautilus entre-temps, elle est conservée.
- Après chaque écriture, la valeur est relue et une différence est signalée comme une erreur.

## Exécution dans Flatpak

### Permissions

| Permission | Justification |
|---|---|
| `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc` | Affichage GTK. |
| `--nosocket=x11` | Empêche le socket X11 permanent : `flatpak build-finish` de Flatpak 1.16 (celui du CI) l’ajoute de lui-même quand `fallback-x11` est demandé, ce qui donnerait toujours accès à X11. À placer **après** les sockets. |
| `--device=dri` | Accélération graphique : sans elle, GTK4 dessine en logiciel et l’interface devient lente (ajoutée en 1.4.1). |
| `--filesystem=home` | Voir le **vrai chemin** des dossiers. Ce n’est plus en lecture seule depuis la 1.4.2 : `home:ro` ne fonctionnait pas sur openSUSE Tumbleweed, alors que `home` oui (cause non élucidée). Avec GVfs, l’application n’écrit jamais dans les dossiers (des tests vérifient que leur contenu est inchangé) : seul le service GVfs de l’hôte écrit la métadonnée, hors du bac à sable. Avec le moteur `.directory` (KDE, LXQt), c’est l’application qui écrit, d’où l’accès en écriture indispensable. Un accès plus restreint est dangereux : le point de montage vu du bac à sable diffère alors de celui de l’hôte et GVfs écrit dans un arbre que Nautilus ne lit pas, sans erreur. Les dossiers de thèmes de l’hôte sont visibles sans cette permission. Le dossier de données de l’application reste accessible en écriture. |
| `--talk-name=org.gtk.vfs.Metadata` et `org.gtk.vfs.Daemon` | Communiquer avec le démon de métadonnées de GVfs. Sans les deux, l’écriture est refusée. |

Il n’y a pas d’accès au réseau, ni à `org.freedesktop.Flatpak` (pas d’évasion du bac à sable). `tests/project.rs` fige la liste des `finish-args`. Un utilisateur ou un administrateur peut toujours retirer une permission par une surcharge (Flatseal, `flatpak override`, y compris globale ou système) : aucune option du manifeste n’y change rien, l’application détecte donc l’absence d’accès au dossier personnel et indique la commande.

### Le dossier de données de GVfs

Le client GVfs construit le chemin du fichier de métadonnées à partir de `XDG_DATA_HOME`, puis le
transmet au démon de l’hôte, qui y écrit. Dans un bac à sable, cette variable désigne le dossier de
données privé de l’application : l’écriture réussissait, mais dans un fichier que Nautilus ne lit jamais.

`main.rs` relance donc le programme avec `XDG_DATA_HOME` tourné vers le dossier de données de l’hôte (`HOST_XDG_DATA_HOME`,
ou `~/.local/share`), **avant tout appel à GLib qui lirait cette variable**. L’option `--env` du manifeste ne
suffit pas, car Flatpak réimpose la variable. Le dossier propre de l’application (registre, images) est
conservé dans `CUSTICON_DATA_HOME`. `metadata.rs` refuse d’écrire si GLib n’utilise pas le dossier de l’hôte.

### Le sélecteur de dossiers

Le sélecteur de fichiers passe par le portail. Avec l’accès au dossier personnel, il renvoie le vrai chemin.
Un chemin du portail de documents (`/run/user/<id>/doc/...`) serait inutilisable pour Nautilus :
Custicon le détecte et le refuse avec un message.

## Gestionnaires de fichiers et rafraîchissement

Les gestionnaires de fichiers ne surveillent pas les changements d’icône personnalisée : la vue doit être rechargée (F5).
L’interface le rappelle à chaque endroit où cela compte.

## Tests et contrôles

`./check.sh` lance, dans l’ordre : absence de commentaires dans le code, cohérence des versions, validation du fichier `.desktop`
et des métadonnées AppStream, complétude des traductions et typographie française, mise en forme et règles du code (`cargo fmt`,
`clippy`), tests de l’outil de préparation, puis tous les tests (`cargo test`) et ceux du site web (`tests/website.js`, dans WebKit avec `gjs`)
sur un affichage Broadway virtuel, jamais sur la session graphique de l’utilisateur.

Les tests qui touchent à GVfs vérifient les métadonnées réelles et se sautent si le service est absent, sauf avec
`CUSTICON_REQUIRE_METADATA=1` (cas de `check.sh`), où ils échouent.

Les mesures de vitesse sont dans `benches/` : `cargo bench`.

## Traductions

Les textes sont en anglais dans le code et traduits avec gettext (`po/`). La langue française est complète.

## Capture d’écran

`cargo run --features capture -- --capture <écran> --out <fichier.png>` produit une image de l’interface à partir de données
de démonstration, sans ouvrir de fenêtre sur le bureau lorsqu’il est lancé sous Broadway. Ce mode est réservé au développement :
le paquet est compilé sans la fonction `capture`. Les captures de cette documentation sont produites ainsi.

## Sécurité

Custicon lit des fichiers qu’il ne maîtrise pas (pictogrammes choisis, thèmes d’icônes installés, registre
de données) et écrit une métadonnée dans les dossiers de l’utilisateur. Ce qui est garanti :

- **Le contenu des dossiers n’est jamais modifié.** Seul l’attribut `metadata::custom-icon` est écrit, par le
  service GVfs ; sous KDE et LXQt, seule la ligne `Icon=` d’un fichier `.directory` est écrite, et le fichier créé par Custicon est supprimé au retrait. Dans Flatpak, le dossier personnel est accessible en écriture : la garantie repose sur le code et sur les tests, plus sur un montage en lecture seule.
- **Aucun accès au réseau**, et aucune donnée envoyée. Le rendu SVG ne lit rien hors de son propre dossier.
- **Entrées bornées et refusées proprement** (voir « Composition ») : taille de fichier, dimensions des images,
  nombre d’éléments, d’attributs, profondeur et entités des SVG, nombres non finis. Les scripts, objets étrangers et références
  externes d’un SVG sont retirés.
- **Isolation du pictogramme** : un pictogramme SVG est incorporé comme document séparé et ne peut pas modifier
  l’apparence du dossier.
- **Reprise après arrêt brutal** : le registre est écrit avant la métadonnée, avec retour arrière en cas
  d’échec ; l’icône d’origine de l’utilisateur n’est jamais perdue. Le registre est écrit de façon atomique,
  doublé d’une sauvegarde, et validé à la lecture. Un verrou évite que deux programmes s’effacent mutuellement leurs changements.
- **Nettoyage prudent** : une image n’est supprimée que si aucun dossier ne la référence.

## Fonctions de la 1.4

- **Jeux de pictogrammes** : `IconSets` regroupe le thème, Phosphor (1 512, graisse normale), les émoji Fluent monochromes (1 595, noms français
  du CLDR) et les logos Simple Icons (3 467, trois exclus). Un nom enregistré porte son préfixe ; la recherche ignore les accents.
  `Settings.glyph_revision` marque les icônes générées avec une ancienne version d’un jeu, ce qui commande le bandeau de régénération.
- **Sélecteur** : grille virtualisée, catégories, barre latérale (suggestions, récents, favoris) masquée sur fenêtre étroite.
- **Éditeur** : deux colonnes dans un `Adw.BreakpointBin` (une seule colonne sous 600 sp). Le glisser (`Gtk.GestureDrag`) et la molette
  agissent sur le brouillon sans passer par les curseurs, qui suivent.
- **Plusieurs dossiers** : un lot se forme depuis le sélecteur de dossiers, le dépôt de fichiers ou le mode sélection
  de la liste. Il est protégé du rechargement automatique de la fenêtre.
- **Site web** : `data/website/`, page anglaise et page française, diaporama et visionneuse en JavaScript simple, redirection selon la langue
  du navigateur (`language.js`, choix mémorisé). `tests/project.rs` vérifie les liens et `tests/website.js` rejoue ces comportements dans WebKit.

## Fonctions ajoutées après la 1.0

- **Couleur d’accent** : `Settings.accent` (exclusif avec une couleur choisie). L’accent est lu par le portail (`org.freedesktop.appearance`,
  `accent-color`), avec un bleu par défaut. `Service.outdated()` liste les dossiers dont le thème ou l’accent suivi a changé depuis
  la génération, ce qui commande le bandeau de régénération.
- **Pictogramme en texte** : le texte est converti en SVG vectoriel avant l’enregistrement, puis rangé comme une copie de pictogramme.
  La régénération réutilise cette copie et ne dépend donc pas de la police.
- **Styles et apparence mémorisée** : deux fichiers JSON du dossier de données, validés strictement à la lecture ; un fichier abîmé
  donne les valeurs d’origine sans erreur. L’export est atomique quand c’est possible, et écrit directement
  le fichier choisi quand le sélecteur du bac à sable ne donne accès qu’à ce fichier.
- **Retrouver un dossier** : le registre est modifié avant la métadonnée, comme pour `apply`, avec retour arrière ; l’icône d’origine est conservée.
- **Ouverture depuis Nautilus** : `HANDLES_OPEN`, `MimeType=inode/directory` et `Exec=custicon %F`. Une seule instance, qui réutilise sa fenêtre.
