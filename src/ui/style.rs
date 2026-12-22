use std::cell::Cell;

use gtk::gdk;

const STYLE: &str = "
.selected-swatch {
  outline: 2px solid @accent_bg_color;
  outline-offset: 2px;
  border-radius: 99px;
}
.palette-swatch {
  padding: 0;
  min-width: 24px;
  min-height: 24px;
  border-radius: 99px;
}
.change-mark {
  min-width: 8px;
  min-height: 8px;
  border-radius: 99px;
  background-color: @accent_bg_color;
}
.theme-chip {
  padding: 0;
  min-width: 34px;
  min-height: 34px;
  border-radius: 99px;
  border: 1px solid alpha(currentColor, 0.25);
  background-clip: padding-box;
}
.theme-chip-system {
  background-image: linear-gradient(135deg, #f6f5f4 50%, #2e2e32 50%);
}
.theme-chip-light {
  background-image: none;
  background-color: #f6f5f4;
}
.theme-chip-dark {
  background-image: none;
  background-color: #2e2e32;
}
.theme-chip:checked {
  outline: 2px solid @accent_bg_color;
  outline-offset: 2px;
}";

thread_local! {
    static READY: Cell<bool> = const { Cell::new(false) };
}

pub fn ensure() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    if READY.replace(true) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(STYLE);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
