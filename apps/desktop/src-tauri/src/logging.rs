//! Host logging.
//!
//! Logs go to stderr and to a rolling file in the app data directory. The
//! filter comes from `NB_LOG` (a `tracing` filter string) and defaults to
//! something quiet enough to leave on.
//!
//! Nothing here logs note content or credentials: call sites log paths and
//! counts, and anything free-form is passed through
//! [`nb_core::policy::redact`] first.

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

pub fn init() -> Option<WorkerGuard> {
    let filter = EnvFilter::try_from_env("NB_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,notebrowse_app=debug,nb_core=info"));

    let log_dir = dirs::data_dir().map(|d| d.join("NoteBrowse").join("logs"));
    let (writer, guard) = match &log_dir {
        Some(dir) if std::fs::create_dir_all(dir).is_ok() => {
            let appender = tracing_appender::rolling::daily(dir, "notebrowse.log");
            let (w, g) = tracing_appender::non_blocking(appender);
            (Some(w), Some(g))
        }
        _ => (None, None),
    };

    let registry = tracing_subscriber::registry().with(filter).with(
        tracing_subscriber::fmt::layer()
            .with_target(true)
            .with_ansi(true),
    );

    match writer {
        Some(w) => {
            registry
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_ansi(false)
                        .with_writer(w),
                )
                .init();
        }
        None => registry.init(),
    }

    guard
}
