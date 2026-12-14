#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
    // The app takes no other arguments, so anything else is a mistake: say so by
    // the exit code and open no window.
    if !arguments.is_empty() {
        std::process::exit(2);
    }
    tauri::Builder::default()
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
            wizard::wizard_restart_as_administrator
        ])
        .run(tauri::generate_context!())
        .expect("Migrasoft desktop launch failed");
}
