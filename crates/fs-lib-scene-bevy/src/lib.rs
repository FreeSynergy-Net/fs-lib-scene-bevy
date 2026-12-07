//! Pattern: Bridge – the engine side: the host that owns the window is separated from the engine that draws 3D, and only finished pictures and raw input cross the border.
//!
//! This is the only FreeSynergy crate that names Bevy. It holds no rules, no storage, no GUI and no window.
//! The adapter itself is not written yet.

// The engine is pinned and checked by the gates before the adapter uses it.
use bevy as _;
