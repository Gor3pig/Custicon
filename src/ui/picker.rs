use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, pango};

use crate::i18n::{count_text, fill, gettext};
use crate::iconsets::{BRANDS, EMOJI, IconSets, Language, PHOSPHOR, Rank};
use crate::keywords::{PHOSPHOR_KEYWORDS, THEME_KEYWORDS, english_fragments};
use crate::preferences::PickerMemory;
use crate::themes::IconTheme;
use crate::ui::symbolic::SymbolicSvg;
use crate::ui::widgets::{
    breakpoint, choice_header, horizontal, keep_until_closed, name_for_readers, set_margins,
    short_label, vertical, vertical_scroll, with_classes, wrapped_label,
};

pub const THEME: &str = "theme";

const CELL_SIZE: i32 = 24;
const CELL_MARGIN: i32 = 10;
const CHOSEN_SIZE: i32 = 28;
const SIDEBAR_WIDTH: i32 = 200;
const SEARCH_DELAY: Duration = Duration::from_millis(150);
const NARROW_CONDITION: &str = "max-width: 560sp";

type OnFavorite = Box<dyn Fn(&str, bool) -> bool>;

pub struct Request {
    pub theme: IconTheme,
    pub sets: Rc<IconSets>,
    pub current: Option<String>,
    pub folder_name: String,
    pub memory: PickerMemory,
    pub suggestions: Vec<String>,
    pub on_favorite: OnFavorite,
    pub on_chosen: Box<dyn Fn(&str)>,
}

struct Section {
    root: gtk::Box,
    flow: gtk::FlowBox,
}

pub struct Picker {
    pub dialog: adw::Dialog,
    pub set_toggle: adw::ToggleGroup,
    pub search: gtk::SearchEntry,
    pub choose_button: gtk::Button,
    pub favorite_button: gtk::ToggleButton,
    request: Request,
    language: Language,
    category_row: gtk::DropDown,
    status: gtk::Label,
    model: gtk::StringList,
    selection: gtk::SingleSelection,
    grid: gtk::GridView,
    suggested: Section,
    recent: Section,
    favorite: Section,
    selection_image: gtk::Image,
    selection_label: gtk::Label,
    selected: RefCell<Option<String>>,
    favorites: RefCell<Vec<String>>,
    active: RefCell<String>,
    categories: RefCell<Vec<String>>,
    category: RefCell<Option<String>>,
    names: RefCell<Vec<String>>,
    paintables: RefCell<HashMap<(String, i32), Option<gdk::Paintable>>>,
    timer: RefCell<Option<glib::SourceId>>,
    loading: Cell<bool>,
}

impl fmt::Debug for Request {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Request")
            .field("current", &self.current)
            .field("folder_name", &self.folder_name)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Picker {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Picker")
            .field("request", &self.request)
            .field("selected", &self.selected)
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

pub fn category_label(category: &str) -> String {
    match category {
        "arrows" => gettext("Arrows"),
        "brand" => gettext("Logos"),
        "commerce" => gettext("Commerce"),
        "communication" => gettext("Communication"),
        "design" => gettext("Design"),
        "development" => gettext("Development"),
        "editor" => gettext("Editor"),
        "finance" => gettext("Finance"),
        "games" => gettext("Games"),
        "health" => gettext("Health"),
        "map" => gettext("Maps"),
        "media" => gettext("Media"),
        "nature" => gettext("Nature"),
        "objects" => gettext("Objects"),
        "office" => gettext("Office"),
        "people" => gettext("People"),
        "system" => gettext("System"),
        "weather" => gettext("Weather"),
        "smileys" => gettext("Smileys"),
        "food" => gettext("Food"),
        "travel" => gettext("Travel"),
        "activities" => gettext("Activities"),
        "symbols" => gettext("Symbols"),
        "flags" => gettext("Flags"),
        other => capitalized(other),
    }
}

fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    let first = characters.next().into_iter().flat_map(char::to_uppercase);
    first
        .chain(characters.flat_map(char::to_lowercase))
        .collect()
}

fn section(title: &str) -> Section {
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(4)
        .min_children_per_line(3)
        .homogeneous(true)
        .column_spacing(4)
        .row_spacing(4)
        .build();
    let root = vertical(6);
    root.append(&wrapped_label(title, &["caption-heading", "dim-label"]));
    root.append(&flow);
    Section { root, flow }
}

fn exists(request: &Request, name: &str) -> bool {
    match request.sets.for_name(name) {
        Some(icon_set) => icon_set.file(name).is_ok(),
        None => request.theme.glyph_file(name).is_ok(),
    }
}

fn favorite_tooltip(is_favorite: bool) -> String {
    if is_favorite {
        gettext("Remove from Favorites")
    } else {
        gettext("Add to Favorites")
    }
}

impl Picker {
    pub fn new(request: Request) -> Rc<Self> {
        let known = |names: &[String]| -> Vec<String> {
            let known = names.iter().filter(|name| exists(&request, name));
            known.cloned().collect()
        };
        let suggestions = known(&request.suggestions);
        let recent = known(&request.memory.recent);
        let favorites = known(&request.memory.favorites);
        let current_set = request.current.as_deref();
        let current_set = current_set.and_then(|name| request.sets.for_name(name));
        let active = current_set
            .map_or(THEME, |icon_set| icon_set.key())
            .to_owned();
        let dialog = adw::Dialog::builder()
            .title(gettext("Choose a Pictogram"))
            .content_width(780)
            .content_height(640)
            .build();
        let (header, choose_button) =
            choice_header(&dialog, &gettext("Choose"), &gettext("Cancel"));
        let model = gtk::StringList::new(&[]);
        let suggestions_title = fill(
            &gettext("Suggestions for “%s”"),
            &[("%s", &request.folder_name)],
        );
        let selection = gtk::SingleSelection::builder()
            .model(&model)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let picker = Rc::new(Self {
            set_toggle: adw::ToggleGroup::new(),
            search: gtk::SearchEntry::builder()
                .placeholder_text(gettext(
                    "Search by name, in English or French (example: camera, musique)",
                ))
                .build(),
            choose_button,
            favorite_button: with_classes(
                gtk::ToggleButton::builder()
                    .icon_name("starred-symbolic")
                    .valign(gtk::Align::Center)
                    .tooltip_text(favorite_tooltip(false))
                    .build(),
                &["flat"],
            ),
            language: Language::current(),
            category_row: gtk::DropDown::builder()
                .model(&gtk::StringList::new(&[]))
                .valign(gtk::Align::Center)
                .build(),
            status: gtk::Label::builder()
                .xalign(1.0)
                .hexpand(true)
                .css_classes(["caption", "dim-label"])
                .build(),
            grid: gtk::GridView::builder()
                .model(&selection)
                .min_columns(4)
                .max_columns(12)
                .build(),
            model,
            selection,
            suggested: section(&suggestions_title),
            recent: section(&gettext("Recent")),
            favorite: section(&gettext("Favorites")),
            selection_image: gtk::Image::builder().pixel_size(CHOSEN_SIZE).build(),
            selection_label: short_label(&["heading"], pango::EllipsizeMode::End),
            selected: RefCell::new(None),
            favorites: RefCell::new(favorites),
            active: RefCell::new(active),
            categories: RefCell::default(),
            category: RefCell::default(),
            names: RefCell::default(),
            paintables: RefCell::default(),
            timer: RefCell::default(),
            loading: Cell::new(false),
            dialog,
            request,
        });
        picker.build(&header);
        picker.refresh_categories();
        picker.fill(&picker.suggested, &suggestions);
        picker.fill(&picker.recent, &recent);
        picker.fill(&picker.favorite, &picker.favorites.borrow());
        picker.set_selected(picker.request.current.as_deref());
        picker.connect();
        picker.populate();
        keep_until_closed(&picker.dialog, &picker);
        picker
    }

    fn build(&self, header: &adw::HeaderBar) {
        self.add_toggles();
        name_for_readers(&self.favorite_button, &gettext("Favorites"));
        let row = horizontal(10);
        row.append(&self.set_toggle);
        row.append(&self.category_row);
        row.append(&self.status);
        let tools = vertical(8);
        set_margins(&tools, 6, 8, 14);
        tools.append(&self.search);
        tools.append(&row);
        let sections = vertical(12);
        set_margins(&sections, 10, 10, 12);
        for section in [&self.suggested, &self.recent, &self.favorite] {
            sections.append(&section.root);
        }
        let sidebar = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .width_request(SIDEBAR_WIDTH)
            .child(&sections)
            .build();
        let scrolled = vertical_scroll(&self.grid);
        scrolled.set_hexpand(true);
        let body = horizontal(0);
        body.set_vexpand(true);
        body.append(&sidebar);
        body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        body.append(&scrolled);
        self.selection_label.set_hexpand(true);
        let footer = horizontal(10);
        set_margins(&footer, 8, 8, 14);
        footer.append(&self.selection_image);
        footer.append(&self.selection_label);
        footer.append(&self.favorite_button);
        let page = vertical(0);
        page.append(&tools);
        page.append(&body);
        page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        page.append(&footer);
        let view = adw::ToolbarView::new();
        view.add_top_bar(header);
        view.set_content(Some(&page));
        self.dialog.set_child(Some(&view));
        if let Some(narrow) = breakpoint(NARROW_CONDITION) {
            narrow.add_setter(&sidebar, "visible", Some(&false.to_value()));
            self.dialog.add_breakpoint(narrow);
        }
        self.dialog.set_focus(Some(&self.search));
    }

    fn add_toggles(&self) {
        let add = |name: &str, label: &str| {
            let toggle = adw::Toggle::builder().name(name).label(label).build();
            self.set_toggle.add(toggle);
        };
        add(THEME, &gettext("Icon theme"));
        add(PHOSPHOR, "Phosphor");
        add(EMOJI, &gettext("Emoji"));
        add(BRANDS, &gettext("Brands"));
        for icon_set in self.request.sets.user_sets() {
            add(icon_set.key(), icon_set.title(self.language));
        }
        self.set_toggle
            .set_active_name(Some(self.active.borrow().as_str()));
    }

    fn connect(self: &Rc<Self>) {
        self.search.connect_search_changed(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.schedule_search()
        ));
        self.set_toggle.connect_active_name_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |group| {
                let name = group.active_name().map(String::from);
                this.active
                    .replace(name.unwrap_or_else(|| THEME.to_owned()));
                this.refresh_categories();
                this.populate();
            }
        ));
        self.category_row.connect_selected_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |row| this.on_category_changed(row.selected())
        ));
        self.selection.connect_selected_notify(clone!(
            #[weak(rename_to = this)]
            self,
            move |selection| {
                if !this.loading.get()
                    && let Some(name) = this.name_at(selection.selected())
                {
                    this.set_selected(Some(&name));
                }
            }
        ));
        self.grid.connect_activate(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, position| {
                this.selection.set_selected(position);
                if let Some(name) = this.name_at(position) {
                    this.set_selected(Some(&name));
                }
                this.choose();
            }
        ));
        self.favorite_button.connect_toggled(clone!(
            #[weak(rename_to = this)]
            self,
            move |button| this.on_favorite_toggled(button)
        ));
        self.choose_button.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.choose()
        ));
        self.grid.set_factory(Some(&self.cell_factory()));
        self.dialog.connect_closed(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.cancel_search()
        ));
    }

    fn cell_factory(self: &Rc<Self>) -> gtk::SignalListItemFactory {
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                let image = gtk::Image::builder().pixel_size(CELL_SIZE).build();
                set_margins(&image, CELL_MARGIN, CELL_MARGIN, CELL_MARGIN);
                item.set_child(Some(&image));
            }
        });
        factory.connect_bind(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, item| {
                let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                    return;
                };
                let name = item.item().and_downcast::<gtk::StringObject>();
                let image = item.child().and_downcast::<gtk::Image>();
                if let (Some(name), Some(image)) = (name, image) {
                    let name = name.string();
                    image.set_paintable(this.paintable(&name, CELL_SIZE).as_ref());
                    image.set_tooltip_text(Some(&this.label_of(&name)));
                }
            }
        ));
        factory
    }

    fn name_at(&self, position: u32) -> Option<String> {
        let position = usize::try_from(position).ok()?;
        self.names.borrow().get(position).cloned()
    }

    fn label_of(&self, name: &str) -> String {
        let icon_set = self.request.sets.for_name(name);
        icon_set.map_or_else(|| name.to_owned(), |set| set.label(name, self.language))
    }

    fn paintable(&self, name: &str, size: i32) -> Option<gdk::Paintable> {
        let key = (name.to_owned(), size);
        if let Some(found) = self.paintables.borrow().get(&key) {
            return found.clone();
        }
        let found = match self.request.sets.for_name(name) {
            Some(icon_set) => {
                let file = icon_set.file(name).ok();
                file.map(|file| SymbolicSvg::new(&file, size).upcast())
            }
            None => {
                let icon = self.request.theme.paintable(name, size, 1).ok();
                icon.map(|icon| icon.upcast())
            }
        };
        self.paintables.borrow_mut().insert(key, found.clone());
        found
    }

    fn fill(self: &Rc<Self>, section: &Section, names: &[String]) {
        section.flow.remove_all();
        for name in names {
            let image = gtk::Image::builder().pixel_size(CELL_SIZE).build();
            image.set_paintable(self.paintable(name, CELL_SIZE).as_ref());
            let label = self.label_of(name);
            let button = with_classes(
                gtk::Button::builder()
                    .tooltip_text(&label)
                    .child(&image)
                    .build(),
                &["flat"],
            );
            name_for_readers(&button, &label);
            button.connect_clicked(clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                name,
                move |_| this.pick(&name)
            ));
            section.flow.append(&button);
        }
        section.root.set_visible(!names.is_empty());
    }

    fn refresh_categories(&self) {
        let categories = {
            let active = self.active.borrow();
            let icon_set = self.request.sets.get(&active);
            icon_set.map_or_else(Vec::new, |icon_set| icon_set.categories())
        };
        let mut labels = vec![gettext("All")];
        labels.extend(categories.iter().map(|category| category_label(category)));
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        self.loading.set(true);
        self.category_row.set_visible(!categories.is_empty());
        self.categories.replace(categories);
        self.category.replace(None);
        self.category_row
            .set_model(Some(&gtk::StringList::new(&labels)));
        self.category_row.set_selected(0);
        self.loading.set(false);
    }

    fn on_category_changed(&self, position: u32) {
        if self.loading.get() {
            return;
        }
        let index = usize::try_from(position).ok();
        let index = index.and_then(|position| position.checked_sub(1));
        let category = index.and_then(|index| self.categories.borrow().get(index).cloned());
        self.category.replace(category);
        self.populate();
    }

    fn cancel_search(&self) {
        if let Some(waiting) = self.timer.take() {
            waiting.remove();
        }
    }

    fn schedule_search(self: &Rc<Self>) {
        self.cancel_search();
        let source = glib::timeout_add_local_once(
            SEARCH_DELAY,
            clone!(
                #[weak(rename_to = this)]
                self,
                move || {
                    this.timer.take();
                    this.populate();
                }
            ),
        );
        self.timer.replace(Some(source));
    }

    fn search_names(&self, query: &str) -> Vec<String> {
        let active = self.active.borrow();
        let is_theme = *active == THEME;
        let find = |query: &str| {
            if is_theme {
                self.request.theme.symbolic_names(query, usize::MAX)
            } else {
                self.request
                    .sets
                    .search(&active, query, usize::MAX, Rank::Tag)
            }
        };
        let fragments = match active.as_str() {
            THEME => english_fragments(query, THEME_KEYWORDS),
            PHOSPHOR => english_fragments(query, PHOSPHOR_KEYWORDS),
            _ => Vec::new(),
        };
        let mut names = find(query);
        let mut seen: HashSet<String> = names.iter().cloned().collect();
        for fragment in fragments {
            let more = find(fragment);
            names.extend(more.into_iter().filter(|name| seen.insert(name.clone())));
        }
        if let Some(category) = self.category.borrow().as_deref()
            && let Some(icon_set) = self.request.sets.get(&active)
        {
            let members: HashSet<String> =
                icon_set.names_in_category(category).into_iter().collect();
            names.retain(|name| members.contains(name));
        }
        names
    }

    fn populate(&self) {
        let names = self.search_names(&self.search.text());
        let count = names.len();
        self.loading.set(true);
        {
            let shown: Vec<&str> = names.iter().map(String::as_str).collect();
            self.model.splice(0, self.model.n_items(), &shown);
        }
        self.names.replace(names);
        let selected = self.selected.borrow().clone();
        if let Some(name) = selected {
            self.show_in_grid(&name);
        }
        self.loading.set(false);
        self.status.set_text(&if count > 0 {
            count_text("%d pictogram found", "%d pictograms found", count)
        } else {
            gettext("No pictogram found")
        });
    }

    fn show_in_grid(&self, name: &str) {
        let position = self.names.borrow().iter().position(|known| known == name);
        if let Some(position) = position.and_then(|position| u32::try_from(position).ok()) {
            self.selection.set_selected(position);
            self.grid
                .scroll_to(position, gtk::ListScrollFlags::NONE, None);
        } else {
            self.selection.set_selected(gtk::INVALID_LIST_POSITION);
        }
    }

    fn set_selected(&self, name: Option<&str>) {
        let is_favorite =
            name.is_some_and(|name| self.favorites.borrow().iter().any(|known| known == name));
        self.selected.replace(name.map(str::to_owned));
        self.choose_button.set_sensitive(name.is_some());
        self.favorite_button.set_sensitive(name.is_some());
        let was_loading = self.loading.replace(true);
        self.favorite_button.set_active(is_favorite);
        self.loading.set(was_loading);
        self.favorite_button
            .set_tooltip_text(Some(&favorite_tooltip(is_favorite)));
        let label = name.map(|name| self.label_of(name)).unwrap_or_default();
        self.selection_label.set_text(&label);
        let paintable = name.and_then(|name| self.paintable(name, CHOSEN_SIZE));
        self.selection_image.set_paintable(paintable.as_ref());
    }

    pub fn pick(&self, name: &str) {
        self.set_selected(Some(name));
        self.loading.set(true);
        self.show_in_grid(name);
        self.loading.set(false);
    }

    fn on_favorite_toggled(self: &Rc<Self>, button: &gtk::ToggleButton) {
        if self.loading.get() {
            return;
        }
        let Some(name) = self.selected.borrow().clone() else {
            return;
        };
        let wanted = button.is_active();
        if !(self.request.on_favorite)(&name, wanted) {
            self.loading.set(true);
            button.set_active(!wanted);
            self.loading.set(false);
            return;
        }
        let mut favorites = self.favorites.borrow().clone();
        favorites.retain(|known| *known != name);
        if wanted {
            favorites.insert(0, name);
        }
        self.fill(&self.favorite, &favorites);
        self.favorites.replace(favorites);
        button.set_tooltip_text(Some(&favorite_tooltip(wanted)));
    }

    fn choose(&self) {
        let Some(name) = self.selected.borrow().clone() else {
            return;
        };
        (self.request.on_chosen)(&name);
        self.dialog.close();
    }
}
