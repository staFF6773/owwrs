pub fn apply_settings(settings: &webkit6::Settings, user_agent: Option<&str>) {
    settings.set_enable_developer_extras(false);
    settings.set_enable_webrtc(false);
    settings.set_enable_media_stream(false);
    settings.set_enable_encrypted_media(false);
    settings.set_enable_html5_database(false);
    settings.set_enable_html5_local_storage(true);
    settings.set_enable_page_cache(false);
    settings.set_javascript_can_open_windows_automatically(false);
    settings.set_javascript_can_access_clipboard(false);
    settings.set_allow_file_access_from_file_urls(false);
    settings.set_allow_universal_access_from_file_urls(false);
    settings.set_allow_modal_dialogs(true);
    settings.set_media_playback_requires_user_gesture(true);

    match user_agent {
        Some(agent) => settings.set_user_agent(Some(agent)),
        None => settings.set_user_agent_with_application_details(
            Some("Owwrs"),
            Some(env!("CARGO_PKG_VERSION")),
        ),
    }
}
