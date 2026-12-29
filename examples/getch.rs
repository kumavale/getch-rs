use getch_rs::{Getch, Key};
use std::io::{self, IsTerminal};

fn main() -> io::Result<()> {
    let g = Getch::new();

    println!("press `q` to exit");

    loop {
        match g.getch()? {
            Key::Char('q') => break,
            // A zero-byte read at the end of a pipe is reported as Ctrl+Z.
            Key::Ctrl('z') if !io::stdin().is_terminal() => break,
            key => println!("{key:?}"),
        }
    }
    g.restore()
}
