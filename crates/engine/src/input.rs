// SPDX-License-Identifier: GPL-2.0-or-later

/// Something that the player did. Positions are in game pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Move {
        x: i32,
        y: i32,
    },
    /// The left button, at the last position of the pointer.
    Click,
    /// The left button goes down. [`Input::Click`] follows when it comes up.
    MouseDown,
    RightClick,
    MiddleClick,
    WheelUp,
    WheelDown,
    Press(Key),
    /// A key comes up. Only Lua scripts ask for this.
    Release(Key),
    /// Control is held down, which skips text and waits.
    Skip(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Space,
    Escape,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Tab,
    /// F1 to F12.
    F(u8),
    /// `s`, which skips text until the next key or click.
    S,
    /// `a`, which turns pages by itself until the next key or click.
    A,
    /// Another letter, as a capital.
    Letter(u8),
    /// 0 to 9.
    Digit(u8),
    Insert,
    Shift,
}
