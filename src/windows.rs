use std::io;
use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    System::Console::{
        CONSOLE_MODE, ENABLE_ECHO_INPUT, ENABLE_VIRTUAL_TERMINAL_INPUT, GetConsoleMode,
        GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode,
    },
};

pub(super) type Mode = CONSOLE_MODE;

pub(super) fn init() -> io::Result<Mode> {
    update_mode(|_| ENABLE_VIRTUAL_TERMINAL_INPUT)
}

pub(super) fn set_echo(enabled: bool) -> io::Result<()> {
    update_mode(|mode| {
        if enabled {
            mode | ENABLE_ECHO_INPUT
        } else {
            mode & !ENABLE_ECHO_INPUT
        }
    })?;
    Ok(())
}

fn input_handle() -> io::Result<HANDLE> {
    // SAFETY: The process owns the returned handle. We never close it.
    let input = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    if input == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    if input.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "no standard input handle",
        ));
    }
    Ok(input)
}

// Return the previous mode so Getch can restore it on drop.
fn update_mode(update: impl FnOnce(Mode) -> Mode) -> io::Result<Mode> {
    let input = input_handle()?;
    let mut mode = 0;
    // SAFETY: The handle is borrowed from the process and mode is writable.
    if unsafe { GetConsoleMode(input, &mut mode) } == 0 {
        return Err(io::Error::last_os_error());
    }
    set_mode(input, update(mode))?;
    Ok(mode)
}

fn set_mode(input: HANDLE, mode: Mode) -> io::Result<()> {
    // SAFETY: SetConsoleMode borrows the process's standard input handle.
    if unsafe { SetConsoleMode(input, mode) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn restore(mode: &Mode) -> io::Result<()> {
    set_mode(input_handle()?, *mode)
}
