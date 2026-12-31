//! Notices that somebody types, so that the avatar can type along.
use hoodtuber_core::{settings::TypingMode, state::Shared};
use hoodtuber_platform as platform;
use std::time::Duration;

pub async fn run(state: Shared) {
    if !platform::SEES_KEYBOARD {
        return;
    }
    loop {
        let watching = state.settings.get().typing == TypingMode::Keys
            && state.status.get().capabilities.keyboard;
        state
            .signals
            .set_typing(watching && platform::key_pressed_recently());
        tokio::time::sleep(Duration::from_millis(if watching { 50 } else { 250 })).await;
    }
}
