#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod log;
mod wizard;

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    // The snapshot worker: a copy of the app that takes a Windows snapshot for the
    // app that started it. It never opens a window.
    #[cfg(windows)]
    if arguments.len() == 1 && arguments[0] == migrasoft_winfs::snapshot::WORKER_ARGUMENT {
        let code = migrasoft_winfs::snapshot::serve(std::io::stdin().lock(), std::io::stdout());
        std::process::exit(code);
    }
    // A copy started with administrator rights by another copy, which is closing.
    // The two must not have their windows open together: the part of Windows that
    // draws them refuses to share its data between two levels of rights.
    #[cfg(windows)]
    let after = arguments.len() == 2 && arguments[0] == migrasoft_winfs::elevate::AFTER_ARGUMENT;
    #[cfg(not(windows))]
    let after = false;
    if after {
        #[cfg(windows)]
        if let Some(process) = arguments[1].to_str().and_then(|text| text.parse().ok()) {
            let wait = std::time::Duration::from_secs(15);
            migrasoft_winfs::elevate::wait_for_exit(process, wait);
            // Its helper processes close a moment after it does.
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    } else if !arguments.is_empty() {
        // The app takes no other arguments, so anything else is a mistake: say so
        // by the exit code and open no window.
        std::process::exit(2);
    }
    tauri::Builder::default()
        // The Windows folder picker, which only the app's own commands open.
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            use tauri::Manager;
            if let Ok(folder) = app.path().app_log_dir() {
                wizard::open_log(&folder);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            wizard::wizard_overview,
            wizard::wizard_applications,
            wizard::wizard_settings,
            wizard::wizard_drives,
            wizard::wizard_start_backup,
            wizard::wizard_find_pcs,
            wizard::wizard_start_send,
            wizard::wizard_start_receive,
            wizard::wizard_continue_receive,
            wizard::wizard_status,
            wizard::wizard_cancel,
            wizard::wizard_find_backups,
            wizard::wizard_open_backup,
            wizard::wizard_start_restore,
            wizard::wizard_save_report,
            wizard::wizard_choose_folder,
            wizard::wizard_restart_as_administrator
        ])
        .run(tauri::generate_context!())
        .expect("Migrasoft desktop launch failed");
}
