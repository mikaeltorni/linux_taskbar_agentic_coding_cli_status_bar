//! Poller config values as the installer reads and saves them.

use serde_json::Value;

use super::report::log;
use super::{Failed, Outcome};
use crate::config::{format_config_value, get_dotted, load_config};
use crate::installer_ops;

/// Read one config value as text.
/// Parameters: key - dotted config key.
/// Returns: the effective value, empty when missing.
pub fn get(key: &str) -> String {
    eprintln!("key={key}");
    let text = get_dotted(&load_config(None), key)
        .map(|value| format_config_value(&value))
        .unwrap_or_default();
    eprintln!("{text}");
    text
}

/// Save one config value.
/// Parameters: key - dotted config key; value - new value.
/// Returns: whether it was saved.
pub fn set(key: &str, value: impl Into<Value>) -> Outcome {
    let value = value.into();
    eprintln!("key={key} value={value}");
    log("INFO", &format!("config set {key}={value}"));
    let status = installer_ops::config_set(key, &value.to_string());
    eprintln!("{status}");
    if status == 0 {
        Ok(())
    } else {
        Err(Failed)
    }
}

/// Parse a whole number inside a range.
/// Parameters: text - digits; range - accepted values.
/// Returns: the number, or none when it is not accepted.
pub fn whole_number(text: &str, range: std::ops::RangeInclusive<u64>) -> Option<u64> {
    eprintln!("text={text} range={range:?}");
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let number = digits
        .then(|| text.parse().ok())
        .flatten()
        .filter(|number| range.contains(number));
    eprintln!("{number:?}");
    number
}

#[cfg(test)]
mod tests {
    use super::whole_number;

    /// Accept only plain digits inside the range.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn whole_numbers_are_digits_inside_the_range() {
        println!("parameters=none");
        for (text, expected) in [
            ("5", Some(5)),
            ("3600", Some(3600)),
            ("4", None),
            ("3601", None),
            ("", None),
            ("+7", None),
            ("7.5", None),
            ("99999999999999999999999", None),
        ] {
            assert_eq!(whole_number(text, 5..=3600), expected, "{text}");
        }
        println!("None");
    }
}
