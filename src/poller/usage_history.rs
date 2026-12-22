//! Retained usage samples per rate-limit window, joined across resets and idle breaks.
use serde_json::Value;

/// Retained usage samples per window for the adaptive forecast history.
pub const FORECAST_HISTORY_MAX_SAMPLES: usize = 240;

/// Maximum age of retained usage history relative to the newest sample.
pub const FORECAST_HISTORY_MAX_AGE: f64 = 6.0 * 3600.0;

/// Percentage points a reading may drop through rounding before it counts as a reset.
pub const USAGE_DIP_TOLERANCE: f64 = 2.0;

/// Read the retained usage history of a prior window snapshot.
/// Parameters: window - previous tick's window with the same label.
/// Returns: retained (observed_at, used_percent) samples in time order.
pub fn parse_usage_history(window: &Value) -> Vec<(f64, f64)> {
    println!("window={window}");
    let mut result: Vec<(f64, f64)> = window["usage_history"].as_array().into_iter().flatten()
        .filter_map(|row| row["observed_at"].as_f64().zip(row["used_percent"].as_f64()))
        .filter(|(at, used)| at.is_finite() && used.is_finite())
        .collect();
    result.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    println!("{result:?}");
    result
}

/// Move retained samples so the newest one lands on a reading, keeping their measured pace.
/// Parameters: history - retained samples in time order; sample - (observed_at, used_percent) reading that starts a new stretch.
/// Returns: shifted samples ending at the reading; percentages can be negative after a reset.
pub fn join_usage_history(history: Vec<(f64, f64)>, sample: (f64, f64)) -> Vec<(f64, f64)> {
    println!("history={history:?}, sample={sample:?}");
    let result = match history.last().copied() {
        Some((last_at, last_used)) => history.into_iter()
            .map(|(at, used)| (at + sample.0 - last_at, used + sample.1 - last_used))
            .collect(),
        None => vec![sample],
    };
    println!("{result:?}");
    result
}

/// Drop samples beyond the age and count limits while keeping the latest measured rise.
/// Parameters: history - retained samples in time order.
/// Returns: pruned samples that still contain the latest rise, when one was measured.
fn prune_usage_history(mut history: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    println!("history={history:?}");
    let newest = history.last().map_or(0.0, |(at, _)| *at);
    let expired = history.partition_point(|(at, _)| newest - at > FORECAST_HISTORY_MAX_AGE);
    let before_last_rise = history.windows(2).rposition(|pair| pair[1].1 > pair[0].1);
    history.drain(..before_last_rise.map_or(expired, |index| expired.min(index)));
    history.drain(..history.len().saturating_sub(FORECAST_HISTORY_MAX_SAMPLES));
    println!("{history:?}");
    history
}

/// Fold a reading into the retained history.
/// Parameters: history - prior retained samples; sample - current (observed_at, used_percent) reading; started - start of the earliest running turn; read_gap - longest normal gap between readings in seconds.
/// Returns: pruned nondecreasing history; resets and idle breaks are joined, and unchanged readings only extend the last flat stretch.
pub fn retain_usage_history(mut history: Vec<(f64, f64)>, sample: (f64, f64), started: f64, read_gap: f64) -> Vec<(f64, f64)> {
    println!("history={history:?}, sample={sample:?}, started={started}, read_gap={read_gap}");
    if let Some((last_at, last_used)) = history.last().copied() {
        let reset = last_used - sample.1 > USAGE_DIP_TOLERANCE;
        let idle_break = started > last_at && sample.0 - last_at > read_gap;
        if sample.0 == last_at && !reset {
            history.pop();
            history.push((last_at, sample.1.max(last_used)));
        } else if sample.0 >= last_at {
            if reset || idle_break {
                history = join_usage_history(history, sample);
            } else {
                let used = sample.1.max(last_used);
                if history.iter().rev().take(2).filter(|(_, prior)| *prior == used).count() == 2 {
                    history.pop();
                }
                history.push((sample.0, used));
            }
        }
    } else {
        history.push(sample);
    }
    let result = prune_usage_history(history);
    println!("{result:?}");
    result
}
