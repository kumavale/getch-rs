//! Read one key at a time from a Windows or Unix terminal without waiting for Enter.
//!
//! This example prints each key as you press it. Press q, Ctrl+C or Ctrl+Z to quit.
//!
//! ```no_run
//! use getch_rs::{Getch, Key};
//! use std::io;
//!
//! fn main() -> io::Result<()> {
//!     let reader = Getch::try_new()?;
//!     loop {
//!         match reader.getch()? {
//!             Key::Char('q') | Key::Ctrl('c' | 'z') => break,
//!             key => println!("{key:?}"),
//!         }
//!     }
//!     reader.restore()
//! }
//! ```
//!
//! `Getch::try_new()` returns an error if it can't turn off echo and line buffering. Use `Getch::new()` if you also want to read from a file or pipe.
//!
//! The reader tries to restore the terminal settings when it goes out of scope, even if a read fails. The example calls `restore` explicitly to report any errors at the end of the loop.

mod parser;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix as terminal;
#[cfg(windows)]
use windows as terminal;

use std::cell::RefCell;
use std::io::{self, BufRead};

use parser::parse_key;

/// A blocking reader that decodes keys from standard input.
///
/// Use the same reader throughout your input loop. It can read one byte ahead, and dropping it discards that byte.
///
/// All readers share the same input stream and terminal settings. If you create several readers, drop them in reverse order so the original settings are restored last.
///
/// On drop, the reader tries to restore the saved settings and ignores any errors. Call `restore` to check the result.
pub struct Getch {
    original_mode: Option<terminal::Mode>,
    leftover: RefCell<Option<u8>>,
}

/// A key decoded from standard input.
///
/// A terminal can send the same bytes for different keystrokes, such as Tab and Ctrl+I.
///
/// | Input | Variant |
/// | --- | --- |
/// | Enter (CR or LF) | `Char('\r')` |
/// | Tab or Ctrl+I | `Char('\t')` |
/// | Ctrl+C (0x03) | `Ctrl('c')` |
/// | Ctrl+Z (0x1a) or a zero-byte read | `Ctrl('z')` |
/// | NUL (0x00) | `EOF` |
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    /// A NUL byte (0x00). End of input is reported as `Ctrl('z')`.
    EOF,
    /// The backspace byte (0x08), also sent by Ctrl+H.
    Backspace,
    /// The Delete key sequence or the DEL byte (0x7f). Some terminals send DEL when you press Backspace.
    Delete,
    /// A standalone Escape byte (0x1b).
    Esc,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Right arrow.
    Right,
    /// Left arrow.
    Left,
    /// End key.
    End,
    /// Home key.
    Home,
    /// Backward Tab, usually Shift+Tab.
    BackTab,
    /// Insert key.
    Insert,
    /// Page Up key.
    PageUp,
    /// Page Down key.
    PageDown,
    /// A function key, numbered 1 through 12.
    F(u8),
    /// One Unicode scalar value decoded from UTF-8. Both CR and LF become `'\r'`.
    Char(char),
    /// A character preceded by Escape, usually from holding down Alt.
    Alt(char),
    /// A control character, such as Ctrl+C.
    ///
    /// The reader treats Ctrl+H as Backspace, Ctrl+I as Tab and both Ctrl+J and Ctrl+M as Enter.
    ///
    /// Bytes 0x1c through 0x1f map to `Ctrl('4')` through `Ctrl('7')`. A zero-byte read produces `Ctrl('z')`.
    Ctrl(char),
    /// Unrecognized, incomplete or malformed input.
    ///
    /// For unsupported numbered escape sequences, the returned bytes may differ from the original input.
    Other(Vec<u8>),
}

impl Getch {
    /// Creates a reader for a terminal, file or pipe.
    ///
    /// The reader tries to turn off echo and line buffering. If setup fails, you can still read from standard input, but the terminal may echo what you type or wait for Enter.
    ///
    /// # Examples
    ///
    /// This loop stops at the end of a pipe or when it reads a Ctrl+Z byte.
    ///
    /// ```no_run
    /// use getch_rs::{Getch, Key};
    ///
    /// fn main() -> std::io::Result<()> {
    ///     let reader = Getch::new();
    ///     loop {
    ///         match reader.getch()? {
    ///             Key::Ctrl('z') => break,
    ///             key => println!("{key:?}"),
    ///         }
    ///     }
    ///     reader.restore()
    /// }
    /// ```
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self::with_mode(terminal::init().ok())
    }

    /// Creates a reader and turns off echo and line buffering on the terminal.
    ///
    /// Your program can receive Ctrl+C as a key press. On Unix, the reader disables canonical input and terminal-generated signals. On Windows, it enables virtual terminal input and disables line input and processed input.
    ///
    /// # Errors
    ///
    /// Returns an error if standard input is a file or pipe, or if the terminal settings can't be read or changed.
    pub fn try_new() -> io::Result<Self> {
        Ok(Self::with_mode(Some(terminal::init()?)))
    }

    fn with_mode(original_mode: Option<terminal::Mode>) -> Self {
        Self {
            original_mode,
            leftover: RefCell::new(None),
        }
    }

    /// Blocks until it can decode one key from standard input.
    ///
    /// At the end of a file or pipe, each zero-byte read returns `Key::Ctrl('z')`, just like pressing Ctrl+Z. Only a NUL byte produces `Key::EOF`.
    ///
    /// If the first read contains only an Escape byte, the reader returns the Escape key immediately. If a second byte arrives in the same read, the reader may wait for more input to decode an Alt combination or an escape sequence.
    ///
    /// A malformed or incomplete numbered escape sequence produces `Key::Other` with the bytes read so far.
    ///
    /// # Errors
    ///
    /// I/O errors propagate on the first read, immediately after Escape and while reading a numbered escape sequence.
    ///
    /// If a read fails partway through a UTF-8 character or another kind of escape sequence, the reader may return `Key::Other` with the partial input.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use getch_rs::{Getch, Key};
    ///
    /// fn main() -> std::io::Result<()> {
    ///     let reader = Getch::try_new()?;
    ///     match reader.getch()? {
    ///         Key::Char('\r') => println!("Confirm"),
    ///         Key::Esc => println!("Cancel"),
    ///         Key::Up | Key::Down => println!("Move selection"),
    ///         _ => {}
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub fn getch(&self) -> io::Result<Key> {
        read_key(io::stdin().lock(), &mut self.leftover.borrow_mut())
    }

    /// Restores the terminal settings saved when the reader was created.
    ///
    /// This also undoes any changes to echo made since then. If the reader saved no settings, the call succeeds without changing anything.
    ///
    /// # Errors
    ///
    /// Returns the OS error if restoration fails, for example when the terminal disconnects. The call consumes the reader even on failure, so it won't retry on drop.
    pub fn restore(mut self) -> io::Result<()> {
        self.restore_mode()
    }

    fn restore_mode(&mut self) -> io::Result<()> {
        if let Some(mode) = self.original_mode.take() {
            terminal::restore(&mode)?;
        }
        Ok(())
    }
}

impl Drop for Getch {
    fn drop(&mut self) {
        // Restoration can fail even during unwinding, e.g. after a disconnect.
        let _ = self.restore_mode();
    }
}

/// Asks the terminal to echo typed characters.
///
/// This function affects all readers and ignores errors. On Windows, [console echo requires line input], which the reader disables during setup.
///
/// [console echo requires line input]: https://learn.microsoft.com/en-us/windows/console/setconsolemode
pub fn enable_echo_input() {
    let _ = terminal::set_echo(true);
}

/// Asks the terminal to stop echoing typed characters.
///
/// The reader turns off echo during setup, so you rarely need to call this yourself. This function affects all readers, ignores errors and doesn't save the previous setting.
pub fn disable_echo_input() {
    let _ = terminal::set_echo(false);
}

fn read_key(mut source: impl BufRead, leftover: &mut Option<u8>) -> io::Result<Key> {
    if let Some(c) = leftover.take() {
        return parse_key(c, &mut source.bytes());
    }

    // Read up to two bytes to distinguish a standalone Esc from an escape sequence.
    let mut buf = [0; 2];
    match source.read(&mut buf)? {
        0 => Ok(Key::Ctrl('z')),
        1 => match buf[0] {
            b'\x1B' => Ok(Key::Esc),
            c => parse_key(c, &mut source.bytes()),
        },
        2 => {
            let mut second = Some(buf[1]).into_iter();
            let mut iter = second.by_ref().map(Ok).chain(source.bytes());
            let result = parse_key(buf[0], &mut iter);
            // If the parser didn't consume the second byte, save it for the next key.
            *leftover = second.next();
            result
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Getch, Key, disable_echo_input, enable_echo_input, read_key};
    use std::io::{self, BufRead, Read, Write};
    use std::process::{Command, Stdio};

    #[test]
    fn redirected_stdin() -> io::Result<()> {
        // Run in a child so the other tests and the developer's terminal are unaffected.
        const CHILD: &str = "GETCH_RS_REDIRECTED_STDIN_TEST";
        if std::env::var_os(CHILD).is_none() {
            let mut child = Command::new(std::env::current_exe()?)
                .args(["--exact", "tests::redirected_stdin"])
                .env(CHILD, "1")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            child.stdin.take().unwrap().write_all(b"x")?;
            let output = child.wait_with_output()?;
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
            return Ok(());
        }

        assert!(Getch::try_new().is_err());
        let reader = Getch::new();
        assert!(reader.original_mode.is_none());
        enable_echo_input();
        disable_echo_input();
        assert_eq!(reader.getch()?, Key::Char('x'));
        reader.restore()?;

        // Simulate a terminal that was replaced by a pipe before restoration.
        #[cfg(not(target_os = "aix"))]
        {
            #[cfg(windows)]
            let (explicit, automatic) = (0, 0);
            #[cfg(unix)]
            let (explicit, automatic) = {
                let pty = nix::pty::openpty(None, None)?;
                let mode = nix::sys::termios::tcgetattr(pty.slave)?;
                (mode.clone(), mode)
            };
            assert!(Getch::with_mode(Some(explicit)).restore().is_err());
            drop(Getch::with_mode(Some(automatic)));
        }
        Ok(())
    }

    fn assert_keys(mut source: impl BufRead, expected: &[Key]) {
        let mut leftover = None;
        for (index, key) in expected.iter().enumerate() {
            let actual = read_key(&mut source, &mut leftover).unwrap();
            assert_eq!(&actual, key, "key at index {index}");
        }
        assert_eq!(leftover, None);
        assert!(source.fill_buf().unwrap().is_empty());
    }

    #[test]
    fn empty_read_is_ctrl_z_but_a_null_byte_is_eof() {
        assert_keys(&b"\0"[..], &[Key::EOF, Key::Ctrl('z')]);
    }

    #[test]
    fn consecutive_characters_are_returned_once_and_in_order() {
        assert_keys(
            &b"abc"[..],
            &[Key::Char('a'), Key::Char('b'), Key::Char('c')],
        );
    }

    #[test]
    fn initial_read_length_distinguishes_escape_from_alt() {
        assert_keys(&b"\x1bx"[..], &[Key::Alt('x')]);

        // A chained reader makes the first read return just ESC, even with more input queued.
        let source = b"\x1b".chain(&b"x"[..]);
        assert_keys(source, &[Key::Esc, Key::Char('x')]);
    }

    #[test]
    fn a_saved_byte_can_start_a_multibyte_key() {
        assert_keys(
            "xあy\x1b[Az".as_bytes(),
            &[
                Key::Char('x'),
                Key::Char('あ'),
                Key::Char('y'),
                Key::Up,
                Key::Char('z'),
            ],
        );
    }

    #[test]
    fn multibyte_keys_leave_the_next_key_intact() {
        assert_keys(
            "éあ🦀\x1bあ\x1b[24~!".as_bytes(),
            &[
                Key::Char('é'),
                Key::Char('あ'),
                Key::Char('🦀'),
                Key::Alt('あ'),
                Key::F(12),
                Key::Char('!'),
            ],
        );
    }

    #[test]
    fn utf8_can_span_multiple_reads() {
        let source = b"\xe3".chain(&b"\x81\x82!"[..]);
        assert_keys(source, &[Key::Char('あ'), Key::Char('!')]);
    }

    #[test]
    fn invalid_utf8_consumes_at_most_four_bytes() {
        assert_keys(
            &b"\xff\xff\xff\xffx"[..],
            &[Key::Other(vec![0xff; 4]), Key::Char('x')],
        );
    }

    #[test]
    fn malformed_numbered_csi_leaves_the_next_key_intact() {
        assert_keys(
            &b"x\x1b[1;;2~\x1b[Az"[..],
            &[
                Key::Char('x'),
                Key::Other(b"\x1b[1;;2~".to_vec()),
                Key::Up,
                Key::Char('z'),
            ],
        );
    }

    struct BrokenPipe;

    impl Read for BrokenPipe {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn a_saved_character_is_returned_before_the_next_read_error() {
        let mut source = b"ab".chain(io::BufReader::new(BrokenPipe));
        let mut leftover = None;
        assert_eq!(
            read_key(&mut source, &mut leftover).unwrap(),
            Key::Char('a')
        );
        assert_eq!(
            read_key(&mut source, &mut leftover).unwrap(),
            Key::Char('b')
        );
        let error = read_key(&mut source, &mut leftover).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn read_error_during_numbered_csi_is_propagated() {
        let source = b"\x1b[12;".chain(io::BufReader::new(BrokenPipe));
        let error = read_key(source, &mut None).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn read_errors_after_utf8_or_escape_prefixes_return_partial_bytes() {
        for prefix in [&b"\xe3\x81"[..], b"\x1bO", b"\x1b[", b"\x1b[["] {
            let source = prefix.chain(io::BufReader::new(BrokenPipe));
            assert_eq!(
                read_key(source, &mut None).unwrap(),
                Key::Other(prefix.to_vec())
            );
        }
    }
}
