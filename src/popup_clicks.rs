//! Report X11 popup clicks or Right Control transitions to the Shell.
use std::error::Error;
use std::io::{self, Read, Write};
use x11rb::connection::Connection;
use x11rb::protocol::xinput::{ConnectionExt, Device, EventMask, XIEventMask};
use x11rb::protocol::Event;

/// Observe pointer button presses without changing their delivery to X11 clients.
/// Parameters: none.
/// Returns: an error if the X11 connection or output stream fails.
fn report_presses() -> Result<(), Box<dyn Error>> {
    eprintln!("parameters=none");
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    connection.xinput_xi_query_version(2, 1)?.reply()?;
    connection
        .xinput_xi_select_events(
            root,
            &[EventMask {
                deviceid: Device::ALL_MASTER.into(),
                mask: vec![XIEventMask::RAW_BUTTON_PRESS],
            }],
        )?
        .check()?;

    let mut output = io::stdout().lock();
    loop {
        if let Event::XinputRawButtonPress(press) = connection.wait_for_event()? {
            // X11 wheel buttons correspond to Clutter scroll events.
            if (4..=7).contains(&press.detail) {
                continue;
            }
            let pointer = connection
                .xinput_xi_query_pointer(root, press.deviceid)?
                .reply()?;
            if pointer.same_screen {
                writeln!(output, "{} {}", pointer.root_x >> 16, pointer.root_y >> 16)?;
                output.flush()?;
            }
        }
    }
}

/// Publish only Control_R state, including a key held across a Shell reload.
/// Parameters: none.
/// Returns: an error on connection, mapping or pipe failure.
fn report_right_control() -> Result<(), Box<dyn Error>> {
    use x11rb::protocol::xproto::ConnectionExt as _;
    eprintln!("parameters=none");
    let (connection, screen) = x11rb::connect(None)?;
    let setup = connection.setup();
    let mapping = connection
        .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)?
        .reply()?;
    const CONTROL_R: u32 = 0xffe4;
    let codes: Vec<_> = mapping
        .keysyms
        .chunks(mapping.keysyms_per_keycode.into())
        .enumerate()
        .filter(|(_, row)| row.first() == Some(&CONTROL_R))
        .map(|(index, _)| index + usize::from(setup.min_keycode))
        .collect();
    connection.xinput_xi_query_version(2, 1)?.reply()?;
    connection
        .xinput_xi_select_events(
            setup.roots[screen].root,
            &[EventMask {
                deviceid: Device::ALL_MASTER.into(),
                mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE],
            }],
        )?
        .check()?;
    let mut previous = false;
    let mut output = io::stdout().lock();
    loop {
        let keys = connection.query_keymap()?.reply()?.keys;
        let held = codes
            .iter()
            .any(|code| keys[code / 8] & (1 << (code % 8)) != 0);
        if held != previous {
            writeln!(output, "{}", u8::from(held))?;
            output.flush()?;
            previous = held;
        }
        loop {
            match connection.wait_for_event()? {
                Event::XinputRawKeyPress(key) | Event::XinputRawKeyRelease(key)
                    if codes.contains(&(key.detail as usize)) =>
                {
                    break
                }
                _ => {}
            }
        }
    }
}

/// Keep the observer scoped to the parent process's control pipe.
/// Parameters: none.
/// Returns: an error if the observer fails.
fn main() -> Result<(), Box<dyn Error>> {
    eprintln!("parameters=none");
    std::thread::spawn(|| {
        // EOF also stops the watcher if Shell exits without disabling the extension.
        let _ = io::stdin().read(&mut [0]);
        std::process::exit(0);
    });
    if std::env::args().nth(1).as_deref() == Some("--right-control") {
        report_right_control()?;
    } else {
        report_presses()?;
    }
    eprintln!("None");
    Ok(())
}
