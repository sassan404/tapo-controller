mod storage;
mod device;
mod commands;
mod discovery;
mod credentials;
mod color_names;
mod evolving_scenes;
mod live_scenes;
mod scene_commands;
mod scene_settings;
mod scene_start;
mod surprise_generator;
mod scenes;
mod scene_descriptions;
mod scene_designs;
mod saved_scenes;
mod saved_files;
mod segments;
mod session;
mod virtual_strip;
mod music;
mod play;
mod show;
mod strip_looks;
mod logging;
mod log_commands;
mod look_history;

use std::sync::Arc;
use tauri::{
    Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    WindowEvent,
};
use log::{error, info};

use credentials::LoginState;
use device::{connect_saved_strips, new_device_manager};
use music::light_delay::LightDelays;
use music::live_session::{stop_all_live_sessions, stop_app_scenes};
use music::music_commands::{CurrentMusic, Listening};
use play::play_commands::CurrentPlay;
use music::music_looks::{MusicLookLibrary, MusicLookLibraryState};
use show::show_commands::CurrentShow;
use show::show_library::ShowLibrary;
use show::show_library_commands::ShowLibraryState;
use session::{StripStates, RECONNECT_INTERVAL};
use storage::Storage;
use commands::{SceneLibraryState, StorageState};
use saved_scenes::SceneLibrary;

#[cfg(target_os = "macos")]
#[derive(Default)]
struct PendingClose(std::sync::atomic::AtomicBool);

fn hide_to_tray(window: &tauri::Window) {
    window.hide().ok();
    let app = window.app_handle().clone();
    // Without lights, listening only serves the window
    app.state::<Listening>().stop();
    tauri::async_runtime::spawn(async move { stop_app_scenes(&app).await });
}

#[cfg(target_os = "macos")]
fn is_native_fullscreen(window: &tauri::Window) -> bool {
    use objc2_app_kit::{NSWindow, NSWindowStyleMask};

    let native_fullscreen = window.ns_window().ok().map(|pointer| {
        let ns_window = unsafe { &*(pointer as *const NSWindow) };
        ns_window.styleMask().contains(NSWindowStyleMask::FullScreen)
    });
    native_fullscreen.unwrap_or(false) || window.is_fullscreen().unwrap_or(false)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let log_detail = logging::LogDetail::new();
    let error_flag = logging::ErrorFlag::new();

    tauri::Builder::default()
        .plugin(logging::log_plugin(log_detail.until_millis()).skip_logger().build())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            logging::install_panic_hook();
            logging::setup_logger(app.handle(), log_detail.until_millis(), error_flag.clone_flag())?;
            info!("Tapo Controller {} started on {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS);
            app.manage(log_detail);
            app.manage(error_flag);
            #[cfg(target_os = "macos")]
            app.manage(PendingClose::default());

            // Initialize storage with app data dir
            let app_data_dir = app.path().app_data_dir()
                .expect("Failed to get app data dir");
            let storage = Arc::new(Storage::new(app_data_dir));
            let device_manager = new_device_manager();
            let login_state = LoginState::default();
            // Held until the saved password is read, so that auth_status waits for it
            let mut startup_login = login_state.clone().try_write_owned()
                .expect("Nothing else uses the login yet");

            // Store state for commands
            app.manage(StorageState(storage.clone()));
            app.manage(device_manager.clone());
            app.manage(login_state);
            app.manage(StripStates::default());
            app.manage(LightDelays::new(storage.load_settings().light_delay_milliseconds));
            app.manage(CurrentMusic::default());
            app.manage(Listening::default());
            app.manage(CurrentPlay::default());
            app.manage(MusicLookLibraryState(MusicLookLibrary::new(storage.music_looks_path())));
            app.manage(CurrentShow::default());
            app.manage(ShowLibraryState(ShowLibrary::new(storage.shows_path())));
            app.manage(SceneLibraryState(SceneLibrary::new(storage.scenes_path())));
            app.manage(scene_commands::LastSurprises::default());
            app.manage(look_history::LookHistory::default());

            // Auto-reconnect in background
            let storage_clone = storage.clone();
            let app_handle = app.handle().clone();

            tauri::async_runtime::spawn(async move {
                *startup_login = commands::restore_saved_login(&app_handle, storage_clone).await;
                drop(startup_login);

                // Auto-reconnect saved devices
                connect_saved_strips(&app_handle).await;

                // Connect strips that were off or unreachable when they come back
                loop {
                    tokio::time::sleep(RECONNECT_INTERVAL).await;
                    connect_saved_strips(&app_handle).await;
                }
            });

            // Build tray menu
            let show_item = MenuItem::with_id(app, "show", "Show App", true, None::<&str>)?;
            let separator1 = MenuItem::with_id(app, "sep1", "─── Quick Actions ───", false, None::<&str>)?;
            let on_item = MenuItem::with_id(app, "turn_on", "Turn On", true, None::<&str>)?;
            let off_item = MenuItem::with_id(app, "turn_off", "Turn Off", true, None::<&str>)?;
            let b25_item = MenuItem::with_id(app, "brightness_25", "Brightness 25%", true, None::<&str>)?;
            let b50_item = MenuItem::with_id(app, "brightness_50", "Brightness 50%", true, None::<&str>)?;
            let b100_item = MenuItem::with_id(app, "brightness_100", "Brightness 100%", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let menu = Menu::with_items(app, &[
                &show_item,
                &separator1,
                &on_item,
                &off_item,
                &b25_item,
                &b50_item,
                &b100_item,
                &quit_item,
            ])?;

            let _tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Tapo Controller")
                .icon(app.default_window_icon().unwrap().clone())
                .on_menu_event(move |app, event| {
                    let dm = app.state::<device::DeviceManager>();
                    match event.id.as_ref() {
                        "show" => {
                            if let Some(window) = app.get_webview_window("main") {
                                window.show().ok();
                                window.set_focus().ok();
                            }
                        }
                        "turn_on" => {
                            let dm = dm.inner().clone();
                            tauri::async_runtime::spawn(async move {
                                let devices = dm.read().await;
                                if let Some(device) = device::tray_device(&devices) {
                                    if let Err(error) = device.turn_on().await {
                                        error!("Tray: turn on failed: {error}");
                                    }
                                }
                            });
                        }
                        "turn_off" => {
                            let dm = dm.inner().clone();
                            tauri::async_runtime::spawn(async move {
                                let devices = dm.read().await;
                                if let Some(device) = device::tray_device(&devices) {
                                    if let Err(error) = device.turn_off().await {
                                        error!("Tray: turn off failed: {error}");
                                    }
                                }
                            });
                        }
                        "brightness_25" | "brightness_50" | "brightness_100" => {
                            let brightness: u8 = match event.id.as_ref() {
                                "brightness_25" => 25,
                                "brightness_50" => 50,
                                _ => 100,
                            };
                            let dm = dm.inner().clone();
                            tauri::async_runtime::spawn(async move {
                                let devices = dm.read().await;
                                if let Some(device) = device::tray_device(&devices) {
                                    if let Err(error) = device.turn_on().await {
                                        error!("Tray: turn on failed: {error}");
                                    }
                                    if let Err(error) = device.dim(brightness).await {
                                        error!("Tray: set brightness failed: {error}");
                                    }
                                }
                            });
                        }
                        "quit" => {
                            // Gives the lights back first
                            let app = app.clone();
                            tauri::async_runtime::spawn(async move {
                                stop_all_live_sessions(&app, "quitting").await;
                                app.exit(0);
                            });
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            window.show().ok();
                            window.set_focus().ok();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_page_load(|webview, payload| {
            // A page that is loaded again cannot say that it stopped listening
            if webview.label() == "main" && payload.event() == tauri::webview::PageLoadEvent::Started {
                if let Some(listening) = webview.app_handle().try_state::<Listening>() {
                    listening.stop();
                }
            }
        })
        .on_window_event(|window, event| {
            // The window of the virtual strip really closes, and stops nothing
            if window.label() != "main" {
                return;
            }
            // Close to tray instead of quitting. Live scenes need the window, while music goes on.
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    #[cfg(target_os = "macos")]
                    if is_native_fullscreen(window) {
                        use std::sync::atomic::Ordering;
                        let pending = window.app_handle().state::<PendingClose>();
                        pending.0.store(true, Ordering::SeqCst);
                        if let Err(error) = window.set_fullscreen(false) {
                            error!("Could not leave full screen before closing: {error}");
                            pending.0.store(false, Ordering::SeqCst);
                            hide_to_tray(window);
                        }
                        return;
                    }
                    hide_to_tray(window);
                }
                #[cfg(target_os = "macos")]
                WindowEvent::Resized(_) => {
                    use std::sync::atomic::Ordering;
                    let pending = window.app_handle().state::<PendingClose>();
                    if pending.0.load(Ordering::SeqCst) && !is_native_fullscreen(window) {
                        pending.0.store(false, Ordering::SeqCst);
                        hide_to_tray(window);
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::login,
            commands::logout,
            commands::auth_status,
            commands::list_devices,
            commands::delete_device,
            commands::add_device,
            commands::reconnect_device,
            commands::discover_devices_cmd,
            commands::now_on_strip,
            commands::paint_segments,
            commands::set_motion,
            commands::start_painting,
            commands::list_scenes,
            scene_commands::start_scene,
            commands::list_saved_scenes,
            scene_commands::surprise_design,
            scene_commands::save_scene,
            scene_commands::go_back,
            commands::rename_saved_scene,
            commands::delete_saved_scene,
            commands::device_power,
            commands::device_brightness,
            commands::device_color,
            commands::device_temperature,
            commands::get_saved_credentials,
            music::music_commands::music_color_sets,
            music::music_commands::microphones,
            music::music_commands::start_music,
            music::music_commands::update_music,
            music::music_commands::change_music_look,
            music::music_commands::change_music_source,
            music::music_commands::start_listening,
            music::music_commands::update_listening,
            music::music_commands::stop_listening,
            music::music_commands::rules_from_style,
            music::music_commands::test_light_rule,
            music::music_looks::list_music_looks,
            music::music_looks::save_music_look,
            music::music_looks::rename_music_look,
            music::music_looks::delete_music_look,
            music::music_commands::start_calibration,
            music::music_commands::stop_music,
            music::music_commands::music_status,
            music::music_commands::light_delay,
            music::music_commands::set_light_delay,
            play::play_commands::start_play,
            play::play_commands::update_play,
            play::play_commands::press_light,
            play::play_commands::release_light,
            show::show_commands::open_map,
            show::show_commands::open_song,
            show::show_commands::design_show_for_map,
            show::show_commands::cancel_song_analysis,
            show::show_commands::next_variation,
            show::show_commands::unsaved_show_title,
            show::show_commands::open_show,
            show::show_commands::play_show,
            show::show_commands::pause_show,
            show::show_commands::seek_show,
            show::show_commands::set_show_volume,
            show::show_commands::stop_show,
            show::show_library_commands::list_saved_shows,
            show::show_library_commands::save_show,
            show::show_library_commands::open_saved_show,
            show::show_library_commands::find_saved_song,
            show::show_library_commands::rename_saved_show,
            show::show_library_commands::delete_saved_show,
            show::show_editor_commands::edited_show,
            show::show_editor_commands::update_show_moments,
            show::show_editor_commands::song_waveform,
            show::show_editor_commands::open_midi,
            show::show_editor_commands::midi_moments,
            virtual_strip::virtual_strip_view,
            virtual_strip::open_virtual_strip_window,
            log_commands::read_logs,
            log_commands::set_log_detail,
            log_commands::has_unread_errors,
            log_commands::clear_logs,
            log_commands::save_logs_copy,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                // The window of the virtual strip can be visible while the main one is hidden
                let hidden_main = app_handle.get_webview_window("main").filter(|window| !window.is_visible().unwrap_or(false));
                if let Some(window) = hidden_main {
                    window.show().ok();
                    window.set_focus().ok();
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}
