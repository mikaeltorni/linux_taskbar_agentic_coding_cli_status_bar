//! Report X11 button presses while the Shell has a workspace popup open.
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
    report_presses()?;
    eprintln!("None");
    Ok(())
}
