use std::sync::{
    Arc, Mutex,
    mpsc::{self, Receiver},
};

use eframe::egui;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

use crate::{
    debug_log,
    i18n::{Language, Message},
    msg,
};

// Keep the tray icon in the same notification-area slot across launches.
const TRAY_GUID: u128 = 0x8f3c_2a1b_6d5e_4f70_a9c1_b2d3_e4f5_0617;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Start,
    Stop,
    ToggleWindow,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayStatus {
    Idle,
    Recording,
    Saving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TraySnapshot {
    pub status: TrayStatus,
    pub window_hidden: bool,
    pub language: Language,
    pub start_enabled: bool,
}

pub struct Tray {
    icon: TrayIcon,
    start: MenuItem,
    stop: MenuItem,
    show_hide: MenuItem,
    quit: MenuItem,
    snapshot: Option<TraySnapshot>,
}

impl Tray {
    pub fn new(ctx: &egui::Context) -> Result<(Self, Receiver<TrayCommand>), Message> {
        let start = MenuItem::with_id("start-recording", "Start recording", true, None);
        let stop = MenuItem::with_id("stop-recording", "Stop recording", false, None);
        let show_hide = MenuItem::with_id("show-hide-window", "Hide window", true, None);
        let quit = MenuItem::with_id("quit", "Quit", true, None);

        let menu = Menu::new();
        let first_separator = PredefinedMenuItem::separator();
        let second_separator = PredefinedMenuItem::separator();
        for item in [
            &start as &dyn tray_icon::menu::IsMenuItem,
            &stop,
            &first_separator,
            &show_hide,
            &second_separator,
            &quit,
        ] {
            menu.append(item).map_err(menu_error)?;
        }

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_guid(TRAY_GUID)
            .with_icon(build_icon(false)?)
            .with_tooltip("Hidden Screen Recorder")
            .build()
            .map_err(|error| {
                msg!(
                    "Could not create the tray icon: {error}",
                    "Не удалось создать значок в трее: {error}"
                )
            })?;

        let (sender, receiver) = mpsc::channel();
        let sender = Arc::new(Mutex::new(sender));
        let menu_sender = sender.clone();
        let menu_ctx = ctx.clone();
        let start_id = start.id().clone();
        let stop_id = stop.id().clone();
        let show_hide_id = show_hide.id().clone();
        let quit_id = quit.id().clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let command = if event.id == start_id {
                Some(TrayCommand::Start)
            } else if event.id == stop_id {
                Some(TrayCommand::Stop)
            } else if event.id == show_hide_id {
                Some(TrayCommand::ToggleWindow)
            } else if event.id == quit_id {
                Some(TrayCommand::Quit)
            } else {
                None
            };
            if let Some(command) = command {
                if let Ok(sender) = menu_sender.lock() {
                    let _ = sender.send(command);
                }
                menu_ctx.request_repaint();
            }
        })));

        let tray_sender = sender;
        let tray_ctx = ctx.clone();
        let left_clicks = LeftClickFilter::default();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if left_clicks.should_toggle(&event) {
                if let Ok(sender) = tray_sender.lock() {
                    let _ = sender.send(TrayCommand::ToggleWindow);
                }
                tray_ctx.request_repaint();
            }
        }));

        debug_log::write("tray icon created");
        Ok((
            Self {
                icon: tray_icon,
                start,
                stop,
                show_hide,
                quit,
                snapshot: None,
            },
            receiver,
        ))
    }

    pub fn sync(&mut self, snapshot: TraySnapshot) -> Result<(), Message> {
        if self.snapshot == Some(snapshot) {
            return Ok(());
        }
        let previous = self.snapshot;
        let status_changed = previous.is_none_or(|previous| previous.status != snapshot.status);

        self.start
            .set_text(snapshot.language.text("Start recording", "Начать запись"));
        self.stop.set_text(
            snapshot
                .language
                .text("Stop recording", "Остановить запись"),
        );
        self.show_hide.set_text(if snapshot.window_hidden {
            snapshot.language.text("Show window", "Показать окно")
        } else {
            snapshot.language.text("Hide window", "Скрыть окно")
        });
        self.quit.set_text(snapshot.language.text("Quit", "Выход"));
        self.start.set_enabled(snapshot.start_enabled);
        self.stop
            .set_enabled(matches!(snapshot.status, TrayStatus::Recording));

        if status_changed {
            self.icon
                .set_icon(Some(build_icon(snapshot.status != TrayStatus::Idle)?))
                .map_err(|error| {
                    msg!(
                        "Could not update the tray icon: {error}",
                        "Не удалось обновить значок в трее: {error}"
                    )
                })?;
        }
        let tooltip = match snapshot.status {
            TrayStatus::Idle => snapshot
                .language
                .text("Hidden Screen Recorder", "Hidden Screen Recorder"),
            TrayStatus::Recording => snapshot.language.text(
                "Hidden Screen Recorder — Recording",
                "Hidden Screen Recorder — Идёт запись",
            ),
            TrayStatus::Saving => snapshot.language.text(
                "Hidden Screen Recorder — Saving recording…",
                "Hidden Screen Recorder — Сохранение записи…",
            ),
        };
        self.icon.set_tooltip(Some(tooltip)).map_err(|error| {
            msg!(
                "Could not update the tray tooltip: {error}",
                "Не удалось обновить подсказку в трее: {error}"
            )
        })?;

        self.snapshot = Some(snapshot);
        Ok(())
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        MenuEvent::set_event_handler(None);
        TrayIconEvent::set_event_handler::<fn(TrayIconEvent)>(None);
    }
}

fn build_icon(recording: bool) -> Result<Icon, Message> {
    let icon = crate::window::app_icon(recording);
    Icon::from_rgba(icon.rgba, icon.width, icon.height).map_err(|error| {
        msg!(
            "Could not create the tray icon image: {error}",
            "Не удалось создать изображение для трея: {error}"
        )
    })
}

fn menu_error(error: tray_icon::menu::Error) -> Message {
    msg!(
        "Could not build the tray menu: {error}",
        "Не удалось создать меню в трее: {error}"
    )
}

#[derive(Default)]
struct LeftClickFilter {
    ignore_next_left_up: std::sync::atomic::AtomicBool,
}

impl LeftClickFilter {
    fn should_toggle(&self, event: &TrayIconEvent) -> bool {
        use std::sync::atomic::Ordering;
        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Down,
                ..
            } => {
                self.ignore_next_left_up.store(false, Ordering::Relaxed);
                false
            }
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                // Windows emits WM_LBUTTONUP after WM_LBUTTONDBLCLK; skip that
                // second release so double-clicking toggles the window once.
                self.ignore_next_left_up.store(true, Ordering::Relaxed);
                false
            }
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => !self.ignore_next_left_up.swap(false, Ordering::Relaxed),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tray_icon::{Rect, TrayIconId, dpi::PhysicalPosition};

    fn click(button: MouseButton, button_state: MouseButtonState) -> TrayIconEvent {
        TrayIconEvent::Click {
            id: TrayIconId::new("tray"),
            rect: Rect::default(),
            position: PhysicalPosition::default(),
            button,
            button_state,
        }
    }

    fn double_click(button: MouseButton) -> TrayIconEvent {
        TrayIconEvent::DoubleClick {
            id: TrayIconId::new("tray"),
            rect: Rect::default(),
            position: PhysicalPosition::default(),
            button,
        }
    }

    #[test]
    fn double_click_toggles_once_and_recovers_for_next_click() {
        let filter = LeftClickFilter::default();

        // Single click toggles once on release.
        assert!(!filter.should_toggle(&click(MouseButton::Left, MouseButtonState::Down)));
        assert!(filter.should_toggle(&click(MouseButton::Left, MouseButtonState::Up)));

        // Double-click emits Down, Up, DoubleClick, Up -> toggles only once.
        assert!(!filter.should_toggle(&click(MouseButton::Left, MouseButtonState::Down)));
        assert!(filter.should_toggle(&click(MouseButton::Left, MouseButtonState::Up)));
        assert!(!filter.should_toggle(&double_click(MouseButton::Left)));
        assert!(!filter.should_toggle(&click(MouseButton::Left, MouseButtonState::Up)));

        // If the second release was missed (e.g. dragged away), the next Down resets state.
        assert!(!filter.should_toggle(&double_click(MouseButton::Left)));
        assert!(!filter.should_toggle(&click(MouseButton::Left, MouseButtonState::Down)));
        assert!(filter.should_toggle(&click(MouseButton::Left, MouseButtonState::Up)));

        // Right-click never toggles.
        assert!(!filter.should_toggle(&click(MouseButton::Right, MouseButtonState::Up)));
        assert!(!filter.should_toggle(&double_click(MouseButton::Right)));
    }
}
