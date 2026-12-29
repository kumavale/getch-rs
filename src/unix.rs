use nix::sys::termios::{LocalFlags, SetArg, Termios, tcgetattr, tcsetattr};
use std::io;

pub(super) type Mode = Termios;

pub(super) fn init() -> io::Result<Mode> {
    let stdin = io::stdin();
    let original = tcgetattr(&stdin)?;
    let mut mode = original.clone();
    // Read immediately, deliver control characters as keys and disable echo.
    mode.local_flags
        .remove(LocalFlags::ICANON | LocalFlags::ISIG | LocalFlags::ECHO);
    tcsetattr(&stdin, SetArg::TCSADRAIN, &mode)?;
    Ok(original)
}

pub(super) fn set_echo(enabled: bool) -> io::Result<()> {
    let stdin = io::stdin();
    let mut mode = tcgetattr(&stdin)?;
    mode.local_flags.set(LocalFlags::ECHO, enabled);
    tcsetattr(&stdin, SetArg::TCSADRAIN, &mode)?;
    Ok(())
}

pub(super) fn restore(mode: &Mode) -> io::Result<()> {
    tcsetattr(io::stdin(), SetArg::TCSADRAIN, mode)?;
    Ok(())
}
