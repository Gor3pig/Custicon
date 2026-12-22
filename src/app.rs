use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio};

use crate::config::{APP_ID, APP_NAME, development_data, resources};
use crate::environment::{Desktop, data_home};
use crate::error::{CusticonError, Result};
use crate::i18n::gettext;
use crate::iconsets::PHOSPHOR;
use crate::service::{Service, Surroundings};
use crate::store::Store;
use crate::themes::{active_icon_theme, system_accent_color};
use crate::ui::about::{about_dialog, open_help};
use crate::ui::widgets::with_classes;
use crate::ui::window::MainWindow;

const ICON_SIZES: [u32; 9] = [16, 24, 32, 48, 64, 96, 128, 256, 512];

#[derive(Debug)]
pub struct App {
    pub application: adw::Application,
    desktop: Rc<Desktop>,
    service: Rc<Service>,
    main: RefCell<Option<Rc<MainWindow>>>,
}

pub fn service_in(folder: &Path, desktop: &Rc<Desktop>) -> Service {
    let known = Rc::clone(desktop);
    Service::new(
        Store::new(folder),
        Surroundings {
            theme_name: Box::new(move || active_icon_theme(&known)),
            accent_color: Box::new(system_accent_color),
            search_dirs: None,
            backend: desktop.backend(),
            icon_sets: resources(),
        },
    )
}

fn check_resources() -> Result<()> {
    let folder = resources().join(PHOSPHOR);
    if folder.is_dir() {
        return Ok(());
    }
    Err(CusticonError::icon_set(format!(
        "the icon sets are not installed: {}",
        folder.display()
    )))
}

pub fn error_window(application: &adw::Application, error: &CusticonError) -> gtk::Window {
    let explanation = gettext(
        "An unexpected error stopped the window from opening. Your folders and icons are not changed.",
    );
    let detail = glib::markup_escape_text(&error.to_string());
    let quit = with_classes(
        gtk::Button::builder()
            .label(gettext("Quit"))
            .halign(gtk::Align::Center)
            .action_name("app.quit")
            .build(),
        &["pill"],
    );
    let page = adw::StatusPage::builder()
        .icon_name("dialog-error-symbolic")
        .title(gettext("Custicon Could Not Start"))
        .description(format!("{explanation}\n\n{detail}"))
        .child(&quit)
        .build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::new());
    view.set_content(Some(&page));
    let window = adw::ApplicationWindow::builder()
        .application(application)
        .title(APP_NAME)
        .default_width(520)
        .default_height(420)
        .content(&view)
        .build();
    window.upcast()
}

fn link_development_icons(source: &Path, target: &Path) -> std::io::Result<()> {
    for size in ICON_SIZES {
        let folder = target.join(format!("hicolor/{size}x{size}/apps"));
        fs::create_dir_all(&folder)?;
        let icon = source.join(format!("custicon-{size}x{size}.png"));
        symlink(icon, folder.join(format!("{APP_ID}.png")))?;
    }
    Ok(())
}

fn add_development_icons(application: &adw::Application) {
    let (Some(data), Some(display)) = (development_data(), gdk::Display::default()) else {
        return;
    };
    let name = format!("custicon-icons-{}", std::process::id());
    let target: PathBuf = std::env::temp_dir().join(name);
    if link_development_icons(&data.join("icons"), &target).is_ok() {
        gtk::IconTheme::for_display(&display).add_search_path(&target);
    }
    application.connect_shutdown(move |_| {
        let _ = fs::remove_dir_all(&target);
    });
}

impl App {
    pub fn new() -> Rc<Self> {
        let desktop = Rc::new(Desktop::current());
        let service = service_in(&data_home().join("custicon"), &desktop);
        Self::with_service(Rc::new(service), desktop, gio::ApplicationFlags::empty())
    }

    pub fn with_service(
        service: Rc<Service>,
        desktop: Rc<Desktop>,
        flags: gio::ApplicationFlags,
    ) -> Rc<Self> {
        let app = Rc::new(Self {
            application: adw::Application::builder()
                .application_id(APP_ID)
                .flags(flags | gio::ApplicationFlags::HANDLES_OPEN)
                .build(),
            desktop,
            service,
            main: RefCell::new(None),
        });
        app.connect();
        app
    }

    fn connect(self: &Rc<Self>) {
        self.application.connect_startup(clone!(
            #[weak(rename_to = this)]
            self,
            move |application| {
                add_development_icons(application);
                this.add_actions();
            }
        ));
        self.application.connect_window_removed(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, window| this.forget_window(window)
        ));
        self.application.connect_activate(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.present();
            }
        ));
        self.application.connect_open(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, files, _| {
                if let Some(main) = this.present() {
                    main.open_files(files);
                }
            }
        ));
    }

    fn forget_window(&self, closed: &gtk::Window) {
        let is_main = |main: &mut Rc<MainWindow>| main.window.upcast_ref::<gtk::Window>() == closed;
        let main = self.main.borrow_mut().take_if(is_main);
        drop(main);
    }

    fn add_actions(self: &Rc<Self>) {
        let quit = gio::ActionEntry::builder("quit")
            .activate(|application: &adw::Application, _, _| {
                let windows = application.windows();
                if windows.is_empty() {
                    application.quit();
                }
                for window in windows {
                    window.close();
                }
            })
            .build();
        let about = gio::ActionEntry::builder("about")
            .activate(|application: &adw::Application, _, _| {
                about_dialog().present(application.active_window().as_ref());
            })
            .build();
        let help = gio::ActionEntry::builder("help")
            .activate(|application: &adw::Application, _, _| {
                open_help(application.active_window().as_ref());
            })
            .build();
        self.application.add_action_entries([quit, about, help]);
        let shortcuts = [
            ("app.quit", "<Control>q"),
            ("app.help", "F1"),
            ("win.add-folder", "<Control>o"),
            ("win.regenerate", "<Control>r"),
            ("win.search", "<Control>f"),
        ];
        for (action, keys) in shortcuts {
            self.application.set_accels_for_action(action, &[keys]);
        }
    }

    pub fn main_window(&self) -> Option<Rc<MainWindow>> {
        self.main.borrow().clone()
    }

    fn present(self: &Rc<Self>) -> Option<Rc<MainWindow>> {
        if let Some(window) = self.application.active_window() {
            window.present();
            return self.main_window();
        }
        if let Err(error) = check_resources() {
            glib::g_critical!("custicon", "the window could not open: {error}");
            error_window(&self.application, &error).present();
            return None;
        }
        let main = MainWindow::new(&self.application, Rc::clone(&self.service), &self.desktop);
        self.main.replace(Some(Rc::clone(&main)));
        main.window.present();
        Some(main)
    }
}
