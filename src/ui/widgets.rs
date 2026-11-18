use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;

pub(super) fn title_icon() -> Option<gtk::Image> {
    let bytes = glib::Bytes::from_static(include_bytes!(
        "../../data/icons/hicolor/48x48/apps/owwrs.png"
    ));
    let texture = gtk::gdk::Texture::from_bytes(&bytes).ok()?;
    let icon = gtk::Image::from_paintable(Some(&texture));
    icon.set_pixel_size(20);
    icon.set_valign(gtk::Align::Center);
    icon.add_css_class("owwrs-title-icon");
    Some(icon)
}

pub(super) fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_tooltip_text(Some(tooltip));
    button.set_focus_on_click(false);
    button.add_css_class("owwrs-nav-button");
    button
}

pub(super) fn menu_button_item(label: &str) -> gtk::Button {
    let label = gtk::Label::new(Some(label));
    label.set_xalign(0.0);

    let button = gtk::Button::new();
    button.set_child(Some(&label));
    button.set_halign(gtk::Align::Fill);
    button.add_css_class("owwrs-menu-item");
    button
}

pub(super) fn menu_check_item(label: &str) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_label(label);
    check.set_halign(gtk::Align::Fill);
    check.set_margin_top(2);
    check.set_margin_bottom(2);
    check.add_css_class("owwrs-menu-check");
    check
}
