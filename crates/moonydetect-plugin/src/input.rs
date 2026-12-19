//! Non-intrusive controller hotkey polling via `ninput`.
//!
//! Only reads the combined button state; it never hooks, filters, or clears
//! controller input, so other plugins (e.g. Ultimate Latency) still see every press.
//!
//! GameCube controllers (Switch GameCube adapter) report the physical R trigger's
//! digital click as `ZR`, not `R`. Hotkeys therefore accept `R` (Pro / Joy-Con),
//! `ZR` (GameCube R), or both.
//!
//! v1.2.2: MoonyDetect uses `R + D-Pad Right`; the Switch Updater HUD uses
//! `R + D-Pad Down`. `R + D-Pad Up` is left to Ultimate Latency.
//! Analog-stick direction bits (16 and above) are ignored so stick drift cannot
//! break an exact combo match.

use std::sync::atomic::{AtomicU64, Ordering};

/// Digital buttons only: bits 0..=15. Drops STICK_L/R direction bits and higher.
const DIGITAL_MASK: u64 = 0xFFFF;

pub struct HotkeyPoller {
    pressed_bits: AtomicU64,
    /// Combos that were held on the previous frame (for rising-edge detection).
    held_prev: AtomicU64,
}

impl HotkeyPoller {
    pub const fn new() -> Self {
        Self {
            pressed_bits: AtomicU64::new(0),
            held_prev: AtomicU64::new(0),
        }
    }

    pub fn poll(&self) {
        // ninput builds a fresh controller on every call, so `pressed_buttons`
        // equals the buttons currently held (including NpadGcState for GameCube).
        let bits = ninput::any::combined_buttons().bits() & DIGITAL_MASK;
        self.pressed_bits.store(bits, Ordering::SeqCst);
    }

    fn bits(&self) -> u64 {
        self.pressed_bits.load(Ordering::SeqCst) & DIGITAL_MASK
    }

    fn edge(&self, slot: u32, held: bool) -> bool {
        let mask = 1u64 << slot;
        let prev = self.held_prev.load(Ordering::SeqCst);
        let was_held = prev & mask != 0;
        let next = if held { prev | mask } else { prev & !mask };
        self.held_prev.store(next, Ordering::SeqCst);
        held && !was_held
    }

    /// True only on the frame a combo becomes held with EXACTLY its own digital
    /// buttons pressed, so holding the combo does not repeat and supersets do not trigger it.
    pub fn combo_just_pressed(&self, slot: u32, combo: ninput::Buttons) -> bool {
        let held = self.bits() == (combo.bits() & DIGITAL_MASK);
        self.edge(slot, held)
    }

    /// v1.2.2: MoonyDetect's OWN hotkey: `R + D-Pad Right`, `ZR + D-Pad Right` (GameCube R), or
    /// `R + ZR + D-Pad Right`, with no other digital button held. Opens + focuses, focuses a
    /// visible but unfocused HUD, or hides it when it is focused.
    /// `R + D-Pad Up` (Ultimate Latency) and `ZL + ZR + D-Pad Down` (Ultrahand) are NOT used.
    pub fn own_hotkey_just_pressed(&self, slot: u32) -> bool {
        let held = moonydetect_core::focus::shoulder_dir_held(
            self.bits(),
            moonydetect_core::focus::Hud::MoonyDetect.own_dir(),
        );
        self.edge(slot, held)
    }

    /// v1.2.2: the Switch Updater HUD's hotkey (`R`/`ZR + D-Pad Down`). When it is pressed,
    /// MoonyDetect yields D-Pad focus but stays visible.
    pub fn peer_hotkey_just_pressed(&self, slot: u32) -> bool {
        let held = moonydetect_core::focus::shoulder_dir_held(
            self.bits(),
            moonydetect_core::focus::Hud::MoonyDetect.peer_dir(),
        );
        self.edge(slot, held)
    }
}

// ---------------------------------------------------------------------------
// v1.2.1: D-Pad-only in-HUD controls.
// ---------------------------------------------------------------------------

/// A lone D-Pad direction (no other digital button held).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dpad {
    Up,
    Down,
    Left,
    Right,
}

impl HotkeyPoller {
    /// Current lone D-Pad direction, or None when no D-Pad button, more than one, or any
    /// non-D-Pad digital button (shoulders, +/-, A/B/X/Y ...) is held. A/B/X/Y and the
    /// analog sticks are never read as controls.
    pub fn lone_dpad(&self) -> Option<Dpad> {
        let b = self.bits();
        let left = ninput::Buttons::LEFT.bits();
        let up = ninput::Buttons::UP.bits();
        let right = ninput::Buttons::RIGHT.bits();
        let down = ninput::Buttons::DOWN.bits();
        let dpad = left | up | right | down;
        if b == 0 || b & !dpad != 0 {
            return None;
        }
        if b == up {
            Some(Dpad::Up)
        } else if b == down {
            Some(Dpad::Down)
        } else if b == left {
            Some(Dpad::Left)
        } else if b == right {
            Some(Dpad::Right)
        } else {
            None
        }
    }
}
