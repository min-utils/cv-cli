use std::future::Future;
use std::io::IsTerminal;
use std::time::Duration;

use indicatif::{ProgressBar, ProgressStyle};

pub fn should_enable_spinner(dry_run: bool, is_tty: bool) -> bool {
    !dry_run && is_tty
}

pub async fn with_spinner<T, F>(label: &str, dry_run: bool, task: F) -> T
where
    F: Future<Output = T>,
{
    if !should_enable_spinner(dry_run, std::io::stderr().is_terminal()) {
        return task.await;
    }

    let spinner = ProgressBar::new_spinner();
    spinner.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap_or_else(|_| ProgressStyle::default_spinner()),
    );
    spinner.set_message(label.to_string());

    tokio::pin!(task);
    let mut show_delay = Box::pin(tokio::time::sleep(Duration::from_millis(300)));
    let mut started = false;

    loop {
        tokio::select! {
            res = &mut task => {
                if started {
                    spinner.finish_and_clear();
                }
                return res;
            }
            _ = &mut show_delay, if !started => {
                started = true;
                spinner.enable_steady_tick(Duration::from_millis(80));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spinner_respects_dry_run_and_tty() {
        assert!(!should_enable_spinner(true, true));
        assert!(!should_enable_spinner(false, false));
        assert!(should_enable_spinner(false, true));
    }
}
