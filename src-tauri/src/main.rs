#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use app_platform::cli::{
    CliOptions, attach_parent_console_if_needed, format_self_check_report, resolve_data_dir,
};
use app_platform::logging::{self, LogLevel};

fn main() {
    let opts = CliOptions::parse_from(std::env::args());

    if opts.show_version || opts.self_check {
        attach_parent_console_if_needed();
    }

    if opts.show_version {
        println!("app-platform {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let data_dir = resolve_data_dir(opts.state_dir.as_deref());
    logging::init_logging(data_dir.as_deref(), LogLevel::Info);

    if opts.self_check {
        println!("{}", format_self_check_report(&opts, data_dir.as_deref()));
        return;
    }

    app_platform_desktop_lib::run(opts);
}
