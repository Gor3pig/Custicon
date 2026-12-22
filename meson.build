project(
  'custicon',
  version: '2.0.0',
  license: 'GPL-3.0-or-later',
  meson_version: '>= 1.0.0',
)

i18n = import('i18n')
gnome = import('gnome')
package_data = get_option('prefix') / get_option('datadir') / 'custicon'

foreach icon_set : ['brands', 'emoji', 'phosphor']
  install_subdir(
    'src' / 'custicon' / icon_set,
    install_dir: package_data,
  )
endforeach

custom_target(
  'custicon',
  output: 'custicon',
  command: [
    find_program('env'),
    'CUSTICON_DATADIR=' + package_data,
    find_program('sh'), '-eu', '-c',
    '"$1" build --release --locked --manifest-path "$2" --target-dir "$3" && cp "$3/release/custicon" "$4"',
    'cargo-build',
    find_program('cargo'),
    meson.project_source_root() / 'Cargo.toml',
    meson.project_build_root() / 'cargo-target',
    '@OUTPUT@',
  ],
  build_by_default: true,
  build_always_stale: true,
  console: true,
  install: true,
  install_dir: get_option('bindir'),
)

subdir('data')
subdir('po')

gnome.post_install(
  gtk_update_icon_cache: true,
  update_desktop_database: true,
)
