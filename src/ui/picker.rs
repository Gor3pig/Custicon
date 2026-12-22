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
    short_label, vertical, vertical_scroll, with_classes,
};

pub const THEME: &str = "theme";
pub const SUGGESTED: &str = "suggested";
pub const RECENT: &str = "recent";
pub const FAVORITES: &str = "favorites";

const CELL_SIZE: i32 = 24;
const CELL_MARGIN: i32 = 10;
const CHOSEN_SIZE: i32 = 28;
const SIDEBAR_WIDTH: f64 = 200.0;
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct Collection {
    key: String,
    title: String,
    begins_group: bool,
}

pub struct Picker {
    pub dialog: adw::Dialog,
    pub split: adw::NavigationSplitView,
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
    list: gtk::ListBox,
    collections: Vec<Collection>,
    suggested: Vec<String>,
    recent: Vec<String>,
    back: gtk::Button,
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

fn exists(request: &Request, name: &str) -> bool {
    match request.sets.for_name(name) {
        Some(icon_set) => icon_set.file(name).is_ok(),
        None => request.theme.glyph_file(name).is_ok(),
    }
}

fn collections(request: &Request, has_suggestions: bool, language: Language) -> Vec<Collection> {
    let mut found = Vec::new();
    let mut add = |key: &str, title: String, begins_group: bool| {
        found.push(Collection {
            key: key.to_owned(),
            title,
            begins_group,
        });
    };
    if has_suggestions {
        let title = fill(
            &gettext("Suggestions for “%s”"),
            &[("%s", &request.folder_name)],
        );
        add(SUGGESTED, title, false);
    }
    add(RECENT, gettext("Recent"), false);
    add(FAVORITES, gettext("Favorites"), false);
    add(THEME, gettext("Icon theme"), true);
    add(PHOSPHOR, "Phosphor".to_owned(), false);
    add(EMOJI, gettext("Emoji"), false);
    add(BRANDS, gettext("Brands"), false);
    for (index, icon_set) in request.sets.user_sets().iter().enumerate() {
        add(
            icon_set.key(),
            icon_set.title(language).to_owned(),
            index == 0,
        );
    }
    found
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
            .width_request(330)
            .content_height(640)
            .height_request(300)
            .build();
        let (header, choose_button) =
            choice_header(&dialog, &gettext("Choose"), &gettext("Cancel"));
        let model = gtk::StringList::new(&[]);
        let language = Language::current();
        let selection = gtk::SingleSelection::builder()
            .model(&model)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let picker = Rc::new(Self {
            split: adw::NavigationSplitView::builder()
                .min_sidebar_width(SIDEBAR_WIDTH)
                .max_sidebar_width(SIDEBAR_WIDTH)
                .show_content(true)
                .vexpand(true)
                .build(),
            search: gtk::SearchEntry::builder()
                .placeholder_text(gettext(
                    "Search by name, in English or French (example: camera, musique)",
                ))
                .build(),
            choose_button,
            favorite_button: with_classes(
                gtk::ToggleButton::builder()
                    .icon_name("non-starred-symbolic")
                    .valign(gtk::Align::Center)
                    .tooltip_text(favorite_tooltip(false))
                    .build(),
                &["flat"],
            ),
            language,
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
                .tab_behavior(gtk::ListTabBehavior::Item)
                .build(),
            model,
            selection,
            list: gtk::ListBox::builder()
                .selection_mode(gtk::SelectionMode::Single)
                .tab_behavior(gtk::ListTabBehavior::Item)
                .css_classes(["navigation-sidebar"])
                .build(),
            collections: collections(&request, !suggestions.is_empty(), language),
            suggested: suggestions,
            recent,
            back: gtk::Button::builder()
                .icon_name("go-previous-symbolic")
                .tooltip_text(gettext("Back"))
                .visible(false)
                .build(),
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
        picker.set_selected(picker.request.current.as_deref());
        picker.connect();
        picker.populate();
        keep_until_closed(&picker.dialog, &picker);
        picker
    }

    fn build(&self, header: &adw::HeaderBar) {
        self.fill_collections();
        name_for_readers(&self.favorite_button, &gettext("Favorites"));
        name_for_readers(&self.search, &gettext("Search Pictograms"));
        name_for_readers(&self.list, &gettext("Sources"));
        name_for_readers(&self.grid, &gettext("Pictogram"));
        name_for_readers(&self.category_row, &gettext("Category"));
        header.pack_start(&self.back);
        let row = horizontal(10);
        row.append(&self.category_row);
        row.append(&self.status);
        let tools = vertical(8);
        set_margins(&tools, 6, 8, 12);
        tools.append(&self.search);
        tools.append(&row);
        self.selection_label.set_hexpand(true);
        let footer = horizontal(10);
        set_margins(&footer, 8, 8, 14);
        footer.append(&self.selection_image);
        footer.append(&self.selection_label);
        footer.append(&self.favorite_button);
        let results = adw::ToolbarView::new();
        results.add_top_bar(&tools);
        results.set_content(Some(&vertical_scroll(&self.grid)));
        let title = gettext("Choose a Pictogram");
        self.split.set_sidebar(Some(&adw::NavigationPage::new(
            &vertical_scroll(&self.list),
            &title,
        )));
        self.split
            .set_content(Some(&adw::NavigationPage::new(&results, &title)));
        let view = adw::ToolbarView::new();
        view.add_top_bar(header);
        view.set_content(Some(&self.split));
        view.add_bottom_bar(&footer);
        view.set_bottom_bar_style(adw::ToolbarStyle::RaisedBorder);
        self.dialog.set_child(Some(&view));
        if let Some(narrow) = breakpoint(NARROW_CONDITION) {
            narrow.add_setter(&self.split, "collapsed", Some(&true.to_value()));
            self.dialog.add_breakpoint(narrow);
        }
        self.dialog.set_focus(Some(&self.search));
    }

    fn fill_collections(&self) {
        for collection in &self.collections {
            let title = short_label(&[], pango::EllipsizeMode::End);
            title.set_text(&collection.title);
            let row = gtk::ListBoxRow::builder()
                .child(&title)
                .tooltip_text(&collection.title)
                .build();
            self.list.append(&row);
        }
        let begins: Vec<bool> = self
            .collections
            .iter()
            .map(|collection| collection.begins_group)
            .collect();
        self.list.set_header_func(move |row, _| {
            let index = usize::try_from(row.index()).ok();
            let begins = index.and_then(|index| begins.get(index)).copied();
            let line = gtk::Separator::new(gtk::Orientation::Horizontal);
            row.set_header(begins.unwrap_or_default().then_some(&line));
        });
        let active = self.active.borrow().clone();
        self.show_collection(&active);
    }

    pub fn show_collection(&self, key: &str) {
        let mut known = self.collections.iter();
        let position = known.position(|collection| collection.key == key);
        let row = position
            .and_then(|position| i32::try_from(position).ok())
            .and_then(|position| self.list.row_at_index(position));
        self.list.select_row(row.as_ref());
    }

    pub fn collection(&self) -> String {
        self.active.borrow().clone()
    }

    fn connect(self: &Rc<Self>) {
        self.search.connect_search_changed(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.schedule_search()
        ));
        self.list.connect_row_selected(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, row| {
                let chosen = row.and_then(|row| usize::try_from(row.index()).ok());
                if let Some(chosen) = chosen.and_then(|index| this.collections.get(index)) {
                    this.active.replace(chosen.key.clone());
                    this.refresh_categories();
                    this.populate();
                }
            }
        ));
        self.list.connect_row_activated(clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _| this.split.set_show_content(true)
        ));
        self.back.connect_clicked(clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.split.set_show_content(false)
        ));
        for property in ["collapsed", "show-content"] {
            self.split.connect_notify_local(
                Some(property),
                clone!(
                    #[weak(rename_to = this)]
                    self,
                    move |split, _| this
                        .back
                        .set_visible(split.is_collapsed() && split.shows_content())
                ),
            );
        }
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
                    let label = this.label_of(&name);
                    image.set_tooltip_text(Some(&label));
                    item.set_accessible_label(&label);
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

    fn kept_names(&self, collection: &str) -> Option<Vec<String>> {
        match collection {
            SUGGESTED => Some(self.suggested.clone()),
            RECENT => Some(self.recent.clone()),
            FAVORITES => Some(self.favorites.borrow().clone()),
            _ => None,
        }
    }

    fn filter_kept(&self, mut names: Vec<String>, query: &str) -> Vec<String> {
        if query.trim().is_empty() {
            return names;
        }
        let mut found: HashMap<String, HashSet<String>> = HashMap::new();
        names.retain(|name| {
            let icon_set = self.request.sets.for_name(name);
            let key = icon_set.map_or(THEME, |icon_set| icon_set.key());
            found
                .entry(key.to_owned())
                .or_insert_with(|| self.find_names(key, query).into_iter().collect())
                .contains(name)
        });
        names
    }

    fn find_names(&self, collection: &str, query: &str) -> Vec<String> {
        let find = |query: &str| {
            if collection == THEME {
                self.request.theme.symbolic_names(query, usize::MAX)
            } else {
                self.request
                    .sets
                    .search(collection, query, usize::MAX, Rank::Tag)
            }
        };
        let fragments = match collection {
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
        names
    }

    fn search_names(&self, query: &str) -> Vec<String> {
        let active = self.active.borrow();
        if let Some(known) = self.kept_names(&active) {
            return self.filter_kept(known, query);
        }
        let mut names = self.find_names(&active, query);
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
        self.show_favorite(is_favorite);
        let label = name.map_or_else(
            || gettext("No pictogram chosen"),
            |name| self.label_of(name),
        );
        self.selection_label.set_text(&label);
        let paintable = name.and_then(|name| self.paintable(name, CHOSEN_SIZE));
        self.selection_image.set_paintable(paintable.as_ref());
    }

    fn show_favorite(&self, is_favorite: bool) {
        self.favorite_button
            .set_tooltip_text(Some(&favorite_tooltip(is_favorite)));
        self.favorite_button.set_icon_name(if is_favorite {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        });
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
        self.favorites.replace(favorites);
        if *self.active.borrow() == FAVORITES {
            self.populate();
        }
        self.show_favorite(wanted);
    }

    fn choose(&self) {
        let Some(name) = self.selected.borrow().clone() else {
            return;
        };
        (self.request.on_chosen)(&name);
        self.dialog.close();
    }
}
