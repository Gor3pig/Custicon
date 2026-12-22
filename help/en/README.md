# Custicon user guide

**English** · [Français](../fr/README.md)

Custicon puts a pictogram on the folder icon of your theme, for the folders you choose, and can also tint the folder
itself. This guide describes every step.

<img src="../../data/screenshots/en-main.png" alt="The main window of Custicon" width="800">

## Contents

**Discover**
- [Getting started](#getting-started)
- [Choosing the pictogram](#choosing-the-pictogram)

**Use**
- [Adjusting the appearance](#adjusting-the-appearance)
- [Applying and seeing the result](#applying-and-seeing-the-result)
- [Managing your folders](#managing-your-folders)
- [Several folders at once](#several-folders-at-once)
- [Corner badge](#corner-badge)
- [Saving and restoring your settings](#saving-and-restoring-your-settings)
- [Repairing folders](#repairing-folders)
- [Removing an icon](#removing-an-icon)
- [After a theme change](#after-a-theme-change)

**Go further**
- [Help, About and keyboard shortcuts](#help-about-and-keyboard-shortcuts)
- [Questions and answers](#questions-and-answers)

## Getting started

On first launch, the window offers to choose a folder. You can also use
**Add Folder** at the top left (Ctrl+O).

1. Choose the folder to customize. It must be inside your home folder.
2. The folder appears in the list on the left, with the folder icon of your theme.
3. The editor opens on the right. The **Apply** button stays disabled until a pictogram is chosen.

> [!NOTE]
> Choosing a folder changes nothing. Nothing is saved until you press **Apply**.

The window opens at a size where everything is visible, adapted to your screen, and remembers the size you give it (and whether it was maximized).

## Choosing the pictogram

Four possibilities, in the **Pictogram** group of the editor: the **Choose…** button opens the list of pictograms, and the arrow next to it (**Other Sources**) offers a file or letters. Under it, **Suggestions** offers a few pictograms
that match the name of the folder (for example a camera for a folder called “Photos”): one click chooses one.

### A system icon, or an icon from a bundled set

**Choose…** opens the list of pictograms. The side bar goes from one source to another:

- **Icon theme**: the pictograms of your current theme.
- **Phosphor**: 1,500 pictograms shipped with Custicon (animals, places, objects, symbols…).
- **Emoji**: about 1,600 monochrome emoji (faces, animals, food, travel, objects…). They are tinted like any other pictogram.
- **Brands**: more than 3,400 logos (GitHub, Docker, Firefox…), handy for project folders. The logos remain the trademarks of their owners.

<img src="../../data/screenshots/en-picker.png" alt="Choosing a pictogram in the icon theme" width="800">

<img src="../../data/screenshots/en-phosphor.png" alt="Choosing a pictogram in the Phosphor set" width="800">

<img src="../../data/screenshots/en-emoji.png" alt="Choosing an emoji" width="800">

<img src="../../data/screenshots/en-brands.png" alt="Choosing a brand logo" width="800">

- Type a word in the search field, in English or in French. The names are in English
  (for example `camera`, `music`, `folder`, `star`), but Custicon also knows French words
  (`maison`, `musique`, `étoile`, `photo`, `chat`, `voiture`…), ignoring accents and case.
  The search stays in place when you switch sources, and also works in your recent pictograms and your favorites.
- The **All** menu under the search field narrows a bundled set to a category (animals, places, objects…).
- The side bar starts with the **Suggestions** for the folder, your **Recent** pictograms and your **Favorites**. The star at the bottom adds or removes the selected pictogram from the favorites.
- On a narrow window, the arrow at the top left goes back to the list of sources.
- Click a pictogram then **Choose**, or double-click it.
- If the current theme does not provide the requested icon, Custicon uses the Adwaita one.
- A pictogram from a bundled set is shown with the name of the set after its name, for example “camera (Phosphor)”.
  These sets ship with Custicon: they do not depend on your theme and stay available after a theme change.
- Emoji have French and English names, so “chat” and “cat” both find the cats. Phosphor and the icon theme also understand
  common French words.

### A file

**SVG or PNG File…**, in the menu next to **Choose…**, lets you use your own image.

- **Tint the Pictogram** applies the chosen color to the image. For an SVG, the original colors are replaced;
  for a PNG, only the shape (the transparency) is kept.
- Turn the tint off to keep the original colors of the image.

### Letters or symbols

**Letters or Symbols…**, in the same menu, lets you type 1 to 3 characters (for example `Z`, `A1`, `é`) that serve as the pictogram.
They are drawn as vectors and tinted like any theme pictogram. A character the font cannot draw is refused with a message.
Choosing an icon or a file clears the text, and the other way round.

### Your own icon sets

Use your own SVG icons as a set, next to Phosphor, Emoji and Brands. Open the main menu, choose **Manage Icon Sets…**, then **Add a Set from a
Folder…**, pick a folder of `.svg` files and give the set a name. Custicon checks each file, keeps a copy in its own data (you can move or
delete the original folder afterwards) and reports how many icons were added and how many were ignored (unreadable, too large, or a second file with
the same name once simplified). The set then has its own line in the side bar of the picker, and its icons are searched by file name.

- The icons are tinted like the Phosphor ones: use simple shapes.
- Up to 8 sets and 2,000 SVG files per set; a file may be up to 2 MB.
- Click a set to see its icons. **Add Icons…** adds several SVG files at once (a file with the name of an existing icon replaces it, an identical one is ignored),
  **Search in this set** narrows the list, and the trash button next to an icon takes it out after a confirmation (a set always keeps at least one icon).
- Adding a folder under a name that already exists replaces that set; the folders customized with it are then reported as outdated, and **Regenerate** updates them.
- **Remove Set**, at the bottom of the page of the set, deletes it but never changes the folders already customized: Custicon keeps a copy of the icons they use.
- Custicon does not check the licence of your icons: make sure you may use them. A backup file never contains images, so on another computer add the set again before restoring.

## Adjusting the appearance

The left column of the editor shows the preview, at four sizes, with the folder icon of your current theme.
The right column sets the rendering.

<img src="../../data/screenshots/en-tint.png" alt="A folder tinted orange with its pictogram" width="800">

- **Folder Tint**: a row of swatches.
  - The crossed swatch (**None**): the folder keeps the color of your icon theme.
  - **System Accent**: the folder takes the accent color chosen in the GNOME settings.
  - The nine colors of the palette (blue, teal, green, yellow, orange, red, pink, purple, slate).
  - The last swatch, a round rainbow (**Custom**), opens a color chooser and then shows the chosen color in its center.

  The relief of the folder (its light and dark areas) is kept, and the theme file is never modified.
  A gray, a white or a black gives a desaturated folder rather than a vivid color.
- **Pictogram Color**: the same row of swatches.
  - **Automatic** (the first swatch): Custicon takes the color of the folder face, tint included, and derives a darker
    color from it, as the Documents or Music folders do.
  - **System Accent**: the accent color chosen in the GNOME settings. When you change it,
    a banner offers to regenerate the icons that follow it.
  - The palette and the custom swatch work as for the folder tint.
- **Size**: from 20% to 300% of the original size.
- **Horizontal** and **Vertical**: the position, from -50% to +50%, from the center of the folder face.
- **Reset to Defaults**, in the menu at the top right of the folder (**Folder Menu**), brings back no tint, the automatic color, and the original size and position.

The sliders move in steps of 0.5% (arrow keys; Page Up and Page Down move by 5%). You can also type a value in the field
next to each slider (size, position, badge size): a value outside the allowed range is brought back to the nearest limit.

You can also act directly on the preview: **drag the pictogram** to move it and **scroll the wheel** over it to resize it.
The sliders follow. On a narrow window, the two columns stack, **Apply** moves to the bottom and the
editor scrolls. On a wide window, the preview is drawn larger.

### Named styles

The **Styles** button (under the preview) saves the current appearance under a name
(folder tint, color, pictogram tint, size and positions, never the pictogram itself). A click on a style applies it
to the current folder; the trash icon deletes it. Styles can be exchanged between machines with
**Export Styles…** and **Import Styles…** in the main menu: an imported style replaces the one with the same name,
and invalid entries are skipped with a count.

### Settings kept for the next folders

At each **Apply**, Custicon remembers the chosen appearance: folder tint, color (automatic or not),
tint, size and positions. The next folder you add starts with these settings, which you can change
freely. The pictogram is never remembered, and folders already customized do not change.
**Reset to Defaults** always goes back to the original Custicon values.

## Applying and seeing the result

Press **Apply**, at the top right. A message confirms the operation.

Settings that are not applied yet are kept while the window is open, even if you go to another folder: a blue dot marks the
folder in the list. **Cancel** gives the folder back its saved settings, or takes a folder you have just added out of the list.
If settings are still waiting when you close the window, Custicon asks before losing them.

> [!IMPORTANT]
> **Most file managers do not refresh their icons by themselves.** Press **F5** in the window of your file manager
> (Nautilus, Nemo, Caja, Dolphin...) to see the change. The same gesture is needed after a removal or a regeneration.

## Managing your folders

The list on the left shows all the customized folders and the ones you have just added, in alphabetical order. Each folder can
show an alert:

<img src="../../data/screenshots/en-states.png" alt="Folders in a special state" width="800">

| Alert | Meaning | What to do |
|---|---|---|
| Folder not found | The folder was deleted, renamed or moved. | **Find the Folder…** (choose its new location) or **Forget This Folder**. |
| Icon changed outside Custicon | You chose another icon with your file manager. Custicon no longer touches it. | **Take Back the Custicon Icon**, or **Forget This Folder**. |
| Icon file missing | The generated image has disappeared. | **Regenerate the Icon**. |
| Metadata unreadable | The metadata of the folder cannot be read. | Try again or forget the folder. |

When the window becomes active again, the list is updated. Your current settings are not lost.

### Searching the list

The magnifier at the top of the list (or Ctrl+F) opens a search field: it filters folders by name or by path,
ignoring accents and case.

### Opening a folder from your file manager

Right-click a folder in your file manager, then **Open with Custicon**. You can also drag a folder onto the window,
or run `flatpak run io.github.gor3pig.Custicon /path/to/folder`. Several folders open as a batch (see below),
and a file is refused. If Custicon is already running, the same window is reused.

### Symbolic links to folders

A link to a folder, for example on your desktop, can have its own icon. With GNOME, Cinnamon and MATE the icon is put on the link
itself: the folder it points to keeps its own icon, and each can look different. With KDE Plasma and LXQt the icon is kept in the
`.directory` file of the real folder, so the link, its target and every other link to that folder share the same icon. A broken link cannot be customized.

### Several folders at once

Two ways to give the same pictogram and the same look to several folders:

- **Add Folder** lets you choose several folders at once, and dropping several folders on the window or opening
  them from your file manager does the same.
- The button with the check mark at the top of the list turns on a **selection mode**: check the folders you want
  (a click on a row checks it), including folders that are already customized.

<img src="../../data/screenshots/en-choosing.png" alt="Folders ticked in selection mode" width="800">

From two folders, the editor shows “3 folders” and the **Apply to 3 Folders** button. Choose the pictogram and
the appearance as usual, then apply: every folder gets them, replacing its previous icon. If some folders fail,
the others are still done and a report lists the failures. Leave the selection mode with **Cancel** or the Escape key. On a narrow window, tick the folders and then press **Set Up 3 Folders**.
To remove the icons of several folders at once, tick them in the selection mode, then choose **Remove 3 Icons…** in the menu at the top right: it asks for confirmation, then a notification offers **Undo** for the whole batch.

## Corner badge

A badge is a small colored disc with its own pictogram, placed in a corner of the folder, next to the central
pictogram. It is handy to mark a state (a lock, a check mark, a star) without hiding the main pictogram.

<img src="../../data/screenshots/en-badge.png" alt="The corner badge settings" width="800">

Turn on **Corner Badge** at the end of the settings. The settings appear:
- **Badge Pictogram**: **Choose…** opens the same picker as the main pictogram (a check mark is proposed first).
- **Corner**: one of the four corners, bottom right by default.
- **Badge Color**: the palette of the pictograms, or your own color.
- **Badge Size**: from 15 % to 50 % of the width of the folder, 30 % by default.

To put only a badge on a folder, click the clear button next to the central pictogram: the badge then stays alone on the folder icon. **Apply** stays available as long as a badge or a central pictogram is set.

The preview shows the badge at once. The badge is stored with the folder, follows regenerations, applies to every folder
of a selection, and is not part of the settings kept for the next folders. Turn the switch off to remove it:
your choices are kept in the editor if you turn it on again.

## Saving and restoring your settings

**Save Settings…** (main menu) writes one file with everything Custicon knows: the customized folders with their
settings, the named styles, the remembered appearance and your recent and favorite pictograms. The file only holds
paths and settings, never images, and a dialog tells you what it contains.

**Restore Settings…** reads such a file, for example after a reinstall or on a new computer. After a confirmation, every icon
is regenerated with the settings of the file. A report tells what happened:
- folders that no longer exist are ignored;
- a folder whose icon was changed outside Custicon is left as it is;
- a pictogram file that has disappeared is reported, without stopping the others;
- your current styles and favorites are kept and completed, and your remembered appearance is not overwritten.

Restoring twice gives the same result. Then press F5 in your file manager.

## Repairing folders

When some folders need a check (the folder was moved or deleted, the icon file is missing, or you changed the icon with your
file manager), a bar **N folders to check** appears at the top of the window. **Repair…** opens a list with one box per problem:

- **Icon file missing**: *Regenerate the icon*, ticked by default because it is safe.
- **Icon changed outside Custicon**: *Take back the Custicon icon*, not ticked: it replaces the icon you chose yourself (that icon is kept
  and given back if you remove the Custicon icon later).
- **Folder not found**: *Forget this folder*, not ticked. To find a moved folder instead, select it in the list and use **Find the Folder…**.

Nothing is changed until you click **Repair**, and only the ticked folders are touched. The bar disappears when nothing is left to check.

## Removing an icon

**Remove Icon**, in the menu at the top right of the folder, acts at once. The folder gets back the icon it had before Custicon:
no custom icon, or the one you chose yourself in your file manager.
The content of the folder is never touched.

Right after a removal, a notification offers **Undo** and stays until you close it: the icon is restored with
its settings, even if the pictogram file has disappeared in the meantime.

**Remove All Icons…** (main menu) does the same for every folder, after confirmation, and shows
a report. It is the right precaution before uninstalling Custicon with data removal.

**Forget This Folder…** (in the same menu, for a folder that is missing or whose icon you changed) simply stops
tracking it after confirmation, without changing the current icon.

## After a theme change

When you change the icon theme, the icons already placed keep the old folder. A banner “Some icons no longer match
your icon theme or accent color” then offers to regenerate them in one click.
**Regenerate All Icons** (main menu, or Ctrl+R) recomputes them with the new theme,
keeping your settings, folder tint included. A bar shows the progress, and you can keep using the window. A message then tells how many icons
were updated; if some were skipped or not found, a report lists them.
Folders whose icon you changed outside Custicon are skipped.

Then press F5 in your file manager.

## Help, About and keyboard shortcuts

At the top of the main menu, three round swatches choose the appearance of Custicon: **System** (the default: Custicon follows
your desktop), **Light** or **Dark**. The choice is kept from one launch to the next.

The main menu contains **Keyboard Shortcuts**, **Help** (F1 key), which opens this guide in the language of your desktop (English or French),
and **About Custicon**. The About dialog shows the version, what is new in this version (**What’s New**),
the support and issue links, the credits and the licenses, including the one of the Phosphor set.

| Shortcut | Action |
|---|---|
| Ctrl+O | Add a folder |
| Ctrl+R | Regenerate all icons |
| Ctrl+F | Search the list of folders |
| F1 | Open the help |
| Ctrl+Q | Quit |

## Questions and answers

**Why do I have to press F5?**
File managers read custom icons when a folder is opened and do not watch for changes.
F5 reloads the content of the window.

**The folder icon is not the one of my theme.**
Custicon uses the `folder` icon of your current theme, following the inheritance between themes.
If your theme only provides a PNG, the result is a bitmap and may look less sharp at large sizes.

**The folder tint is not exactly the color I chose.**
The tint replaces the color of the folder while keeping its relief: light areas stay light and dark areas stay dark.
The result is therefore close to the chosen color, without being identical. A theme whose folder is very light or
very dark gives a paler or darker result.

**How do I back up my settings or copy them to another machine?**
Styles are exported from the main menu. The list of folders and the generated images are in
`~/.var/app/io.github.gor3pig.Custicon/data/custicon/`; since folder paths are specific to each machine,
the list is not meant to be copied as is.

**A letter or a symbol is refused?**
The Custicon font cannot draw this character (color emoji are not supported).
Try a letter, a digit or a common symbol.

**Where are the generated images stored?**
In the data space of the application (`~/.var/app/io.github.gor3pig.Custicon/data/custicon/`).
An uninstall with data removal erases them: remove the icons first.

**How is Custicon updated?**
If you installed it from `custicon.flatpakref`, the Software app offers each new version, or run `flatpak update`; updates are signed.
A copy installed from the `.flatpak` file of a release is not updated by itself: uninstall it (`flatpak uninstall io.github.gor3pig.Custicon`)
and install it again from the `.flatpakref` file, keeping your styles and customized folders as long as you do not add `--delete-data`.
The installation commands are in the [README](../../README.md#installation).

**Why does Custicon ask for access to my home folder?**
For your file manager to see the icon, Custicon has to know the real path of the folder. It asks for access to the home folder
(read and write, because the read-only form did not work on every system, for example openSUSE Tumbleweed).
Custicon never changes what is inside your folders. With GNOME, Cinnamon and MATE the icon is saved by the GVfs service of your session, outside the sandbox. With KDE Plasma (Dolphin) and LXQt (PCManFM-Qt) it is saved in a small hidden `.directory` file inside the folder, which Custicon removes when you remove the icon. Custicon has no network access. The app store flags this permission because it covers all your files.

**Custicon says it cannot see my home folder.**
Access was removed or not granted. Allow it in Settings (Applications, then Custicon),
in Flatseal (**All user files**), or run in a terminal:

```sh
flatpak override --user --filesystem=home io.github.gor3pig.Custicon
```

then restart Custicon. This works for an installation for all users too (a per-user override applies to it).
If the message comes back, a permission override may be removing the access:
`flatpak override --user --show io.github.gor3pig.Custicon` (and `flatpak override --show io.github.gor3pig.Custicon`
for the system-wide override) lists them, and `flatpak override --user --reset io.github.gor3pig.Custicon` deletes
those of your user. The command `flatpak run --command=cat io.github.gor3pig.Custicon /.flatpak-info` shows what the
application really sees.

**The interface feels slow.**
Custicon asks for GPU access (`--device=dri`) so that the interface is drawn by the graphics card. If a permission override removes it,
the interface falls back to software drawing and becomes sluggish: check with `flatpak override --user --show io.github.gor3pig.Custicon` and
restore it with `flatpak override --user --device=dri io.github.gor3pig.Custicon`.

**What changes with KDE Plasma or LXQt?**
The icon is stored in a small hidden `.directory` file inside the folder, so it follows the folder when you copy, move or synchronize it, and it shows up in tools such as Git. Remove the icons in Custicon before moving a folder away, and before uninstalling Custicon with data removal. Dolphin refreshes the icon by itself when you apply or remove it. The folder is drawn by your file manager: with an old version of Qt (Plasma 5), a tinted folder may look different from the preview. On other desktops (Hyprland, sway...), Custicon reads the default folder handler of your session (`mimeapps.list`) to know whether it is Dolphin or PCManFM-Qt. This mode was checked with the real file managers, not yet on every Plasma version.

**Why can only folders inside the home folder be chosen?**
For your file manager to see the icon, Custicon has to write to the real path of the folder. External
drives are not supported in this version.

**My folder is chosen but the icon does not appear in the file manager.**
Press F5. If nothing changes, check whether the folder shows an alert in the Custicon list.
