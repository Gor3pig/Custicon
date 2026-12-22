# Developing Custicon

Custicon is written in Rust with GTK4 and Libadwaita. [architecture.md](architecture.md) (in French)
presents the organization of the code.

## Building from the sources

You need `flatpak`, `flatpak-builder`, the GNOME 51 platform and the Rust extension from Flathub:

```sh
flatpak install flathub org.gnome.Platform//51 org.gnome.Sdk//51 \
    org.freedesktop.Sdk.Extension.rust-stable//26.08
git clone https://github.com/Gor3pig/Custicon.git
cd Custicon
flatpak-builder --user --install --disable-rofiles-fuse --force-clean build-dir \
    build-aux/io.github.gor3pig.Custicon.json
flatpak run io.github.gor3pig.Custicon
```

The package is built from the files of the git repository (the last commit of the `main` branch).
The Rust dependencies are listed in `build-aux/cargo-sources.json`, so the package is compiled without network access.
After any change of `Cargo.lock`, update it (`check.sh` verifies that both files match):

```sh
cargo run --manifest-path build-aux/tools/Cargo.toml -- cargo-sources
```

## Running without installing

```sh
cargo run
```

This uses the data of your user account. Set `CUSTICON_DATA_HOME` to another folder to keep them apart.

## Checks

The `check.sh` script runs every check (tests, validation of the application files, translations):

```sh
./check.sh
```

It needs Rust (the version given in `rust-toolchain.toml`), the development files of GTK4, Libadwaita, cairo,
Pango and libxml2, GVfs, `gettext`, `gpg`, `desktop-file-validate` and `appstreamcli`. The interface tests use
`gtk4-broadwayd`, shipped with GTK4, and a session bus (`dbus-run-session` is used when there is none).
The scripts of the website are tested when `gjs` and WebKitGTK 6.0 are installed.

`cargo test` alone runs every test that does not need a display.

## Conventions

- The code has no comments, and no `unwrap` or `expect`; `check.sh` enforces it. An `unsafe` block needs a written reason.
- Fix the cause of a failing test; never disable or loosen it. A new test must fail when the code it covers is broken.
- Commit messages are written in English and explain why the change is made.
- The interface is written in English and translated with gettext (`po/`). Every new string must be translated
  in `po/fr.po`, and every new source file with texts listed in `po/POTFILES.in`, with French typography (non-breaking spaces before `: ? ! ;` and inside guillemets).
- Releases are described in [publication.md](publication.md).
