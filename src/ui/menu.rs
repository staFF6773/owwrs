use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;

use crate::history::HistoryEntry;

use super::Ui;

impl Ui {
    pub(super) fn refresh_history_menu(self: &Rc<Self>) {
        while let Some(child) = self.history_list.first_child() {
            self.history_list.remove(&child);
        }

        let entries = self.history.borrow().recent(8).unwrap_or_default();

        if entries.is_empty() {
            let label = gtk::Label::new(Some("Sin historial todavía"));
            label.add_css_class("owwrs-muted");
            label.set_margin_top(6);
            label.set_margin_bottom(6);
            self.history_list.append(&label);
            return;
        }

        for entry in entries {
            let button = history_button(&entry);
            let weak = Rc::downgrade(self);
            let target = entry.url.clone();
            button.connect_clicked(move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.navigate(&target);
                    ui.popover.popdown();
                }
            });
            self.history_list.append(&button);
        }
    }
}

fn history_button(entry: &HistoryEntry) -> gtk::Button {
    let title = if entry.title.is_empty() {
        &entry.url
    } else {
        &entry.title
    };

    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_max_width_chars(40);

    let button = gtk::Button::new();
    button.set_child(Some(&label));
    button.set_halign(gtk::Align::Fill);
    button.set_tooltip_text(Some(&entry.url));
    button.add_css_class("owwrs-history-item");
    button
}
