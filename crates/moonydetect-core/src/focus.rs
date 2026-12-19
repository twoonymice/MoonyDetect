//! Directional hotkeys and single-focus switching between the MoonyDetect HUD
//! (top-right) and the Switch Updater in-game HUD (bottom-left). v1.2.2.
//!
//! Pure Rust with no Switch dependencies so the hotkey matching and the
//! focus/visibility state machine can be unit-tested on the host.
//!
//! Hotkeys (exact match on digital buttons; stick direction bits are ignored):
//! - MoonyDetect:        R + D-Pad Right  (Pro/Joy-Con), ZR + D-Pad Right (GameCube R),
//!                       or R + ZR + D-Pad Right.
//! - Switch Updater HUD: R + D-Pad Down, ZR + D-Pad Down, or R + ZR + D-Pad Down.
//! - R + D-Pad Up stays free for Ultimate Latency; ZL + ZR + D-Pad Down is not used
//!   (it is Ultrahand's default combo).
//!
//! Both HUDs may be visible at the same time, but at most one has D-Pad focus:
//! each plugin watches BOTH combos and applies the same deterministic rules, so the
//! two plugins agree without shared memory or SD I/O.

/// Digital buttons only: bits 0..=15 (drops analog-stick direction bits).
pub const DIGITAL_MASK: u64 = 0xFFFF;

pub const BTN_B: u64 = 1 << 1;
pub const BTN_R: u64 = 1 << 7;
pub const BTN_ZL: u64 = 1 << 8;
pub const BTN_ZR: u64 = 1 << 9;
pub const BTN_LEFT: u64 = 1 << 12;
pub const BTN_UP: u64 = 1 << 13;
pub const BTN_RIGHT: u64 = 1 << 14;
pub const BTN_DOWN: u64 = 1 << 15;

/// Which HUD this plugin is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hud {
    MoonyDetect,
    SwitchUpdater,
}

impl Hud {
    /// D-Pad direction of this HUD's own hotkey.
    pub const fn own_dir(self) -> u64 {
        match self {
            Hud::MoonyDetect => BTN_RIGHT,
            Hud::SwitchUpdater => BTN_DOWN,
        }
    }

    /// D-Pad direction of the other HUD's hotkey.
    pub const fn peer_dir(self) -> u64 {
        match self {
            Hud::MoonyDetect => BTN_DOWN,
            Hud::SwitchUpdater => BTN_RIGHT,
        }
    }
}

/// True when `bits` is exactly (R and/or ZR) + `dir`, with no other digital button held.
pub fn shoulder_dir_held(bits: u64, dir: u64) -> bool {
    let b = bits & DIGITAL_MASK;
    let shoulders = b & (BTN_R | BTN_ZR);
    let rest = b & !(BTN_R | BTN_ZR);
    shoulders != 0 && rest == dir
}

/// Rising-edge tracker for one combo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Edge {
    held_prev: bool,
}

impl Edge {
    pub const fn new() -> Self {
        Self { held_prev: false }
    }
    /// True only on the frame `held` becomes true.
    pub fn just_pressed(&mut self, held: bool) -> bool {
        let was = self.held_prev;
        self.held_prev = held;
        held && !was
    }
}

/// What happened to this HUD on one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Events {
    /// Own hotkey was just pressed.
    pub own: bool,
    /// Peer hotkey was just pressed.
    pub peer: bool,
    /// The HUD became visible on this frame (reload data / reset scroll).
    pub just_shown: bool,
    /// Visibility or focus changed on this frame (cancel any hold in progress).
    pub changed: bool,
    /// Focus was yielded to the peer on this frame.
    pub yielded: bool,
}

/// Visibility + focus of one HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusState {
    pub visible: bool,
    pub focused: bool,
}

impl FocusState {
    /// Boot state. Even when configured to start visible, the HUD starts UNFOCUSED so it
    /// never takes the D-Pad until its own hotkey is pressed.
    pub const fn boot(start_visible: bool) -> Self {
        Self { visible: start_visible, focused: false }
    }

    /// Lone D-Pad controls (Up/Down select, 0.6 s Left/Right holds) only run when
    /// this HUD is both visible and focused.
    pub const fn accepts_dpad(&self) -> bool {
        self.visible && self.focused
    }

    /// Own hotkey just pressed:
    /// - hidden -> visible + focused
    /// - visible + unfocused -> visible + focused
    /// - visible + focused -> hidden + unfocused
    pub fn on_own_hotkey(&mut self) -> Events {
        let was_visible = self.visible;
        if !self.visible {
            self.visible = true;
            self.focused = true;
        } else if !self.focused {
            self.focused = true;
        } else {
            self.visible = false;
            self.focused = false;
        }
        Events {
            own: true,
            just_shown: !was_visible && self.visible,
            changed: true,
            ..Events::default()
        }
    }

    /// Peer hotkey just pressed: give up focus, keep visibility unchanged.
    pub fn on_peer_hotkey(&mut self) -> Events {
        let was_focused = self.focused;
        self.focused = false;
        Events { peer: true, changed: was_focused, yielded: was_focused, ..Events::default() }
    }

    /// Hidden by an in-HUD action (e.g. Switch Updater HUD hold D-Pad Left).
    pub fn hide(&mut self) {
        self.visible = false;
        self.focused = false;
    }

    /// Apply one frame of hotkey edges. If (impossibly) both fire on the same frame,
    /// the peer event wins so focus can never be claimed by both HUDs.
    pub fn apply(&mut self, own_just: bool, peer_just: bool) -> Events {
        let mut ev = Events::default();
        if own_just && !peer_just {
            ev = self.on_own_hotkey();
        }
        if peer_just {
            let p = self.on_peer_hotkey();
            ev.peer = true;
            ev.changed |= p.changed;
            ev.yielded |= p.yielded;
        }
        // Invariant: focus requires visibility.
        if !self.visible {
            self.focused = false;
        }
        ev
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u64 = 1 << 0;
    const ZL: u64 = BTN_ZL;

    fn frame(s: &mut FocusState, own: &mut Edge, peer: &mut Edge, hud: Hud, bits: u64) -> Events {
        let o = own.just_pressed(shoulder_dir_held(bits, hud.own_dir()));
        let p = peer.just_pressed(shoulder_dir_held(bits, hud.peer_dir()));
        s.apply(o, p)
    }

    #[test]
    fn hotkey_matching_is_exact() {
        for dir in [BTN_RIGHT, BTN_DOWN] {
            assert!(shoulder_dir_held(BTN_R | dir, dir));
            assert!(shoulder_dir_held(BTN_ZR | dir, dir)); // GameCube R
            assert!(shoulder_dir_held(BTN_R | BTN_ZR | dir, dir));
            // stick bits ignored
            assert!(shoulder_dir_held(BTN_R | dir | (1 << 17), dir));
            // missing shoulder / missing direction
            assert!(!shoulder_dir_held(dir, dir));
            assert!(!shoulder_dir_held(BTN_R, dir));
            // other buttons held -> no match
            assert!(!shoulder_dir_held(BTN_R | dir | A, dir));
            assert!(!shoulder_dir_held(BTN_R | dir | BTN_B, dir));
            assert!(!shoulder_dir_held(ZL | BTN_R | dir, dir));
            assert!(!shoulder_dir_held(BTN_R | dir | BTN_UP, dir));
        }
        // R + D-Pad Up (Ultimate Latency) never matches either HUD.
        for dir in [BTN_RIGHT, BTN_DOWN] {
            assert!(!shoulder_dir_held(BTN_R | BTN_UP, dir));
            assert!(!shoulder_dir_held(BTN_ZR | BTN_UP, dir));
            // ZL + ZR + D-Pad Down (Ultrahand default) never matches either HUD.
            assert!(!shoulder_dir_held(ZL | BTN_ZR | BTN_DOWN, dir));
        }
        assert_eq!(Hud::MoonyDetect.own_dir(), BTN_RIGHT);
        assert_eq!(Hud::MoonyDetect.peer_dir(), BTN_DOWN);
        assert_eq!(Hud::SwitchUpdater.own_dir(), BTN_DOWN);
        assert_eq!(Hud::SwitchUpdater.peer_dir(), BTN_RIGHT);
    }

    #[test]
    fn boot_states() {
        let s = FocusState::boot(false);
        assert_eq!((s.visible, s.focused), (false, false));
        let s = FocusState::boot(true);
        assert_eq!((s.visible, s.focused), (true, false));
        assert!(!s.accepts_dpad());
    }

    #[test]
    fn full_cycle_hidden_own_peer_own_own() {
        let mut s = FocusState::boot(false);
        // hidden -> own hotkey -> visible + focused
        let ev = s.on_own_hotkey();
        assert_eq!((s.visible, s.focused), (true, true));
        assert!(ev.just_shown && s.accepts_dpad());
        // peer hotkey -> visible + unfocused
        let ev = s.on_peer_hotkey();
        assert_eq!((s.visible, s.focused), (true, false));
        assert!(ev.yielded && ev.changed && !s.accepts_dpad());
        // own hotkey while unfocused -> visible + focused
        let ev = s.on_own_hotkey();
        assert_eq!((s.visible, s.focused), (true, true));
        assert!(!ev.just_shown);
        // own hotkey while focused -> hidden + unfocused
        s.on_own_hotkey();
        assert_eq!((s.visible, s.focused), (false, false));
    }

    #[test]
    fn peer_hotkey_while_hidden_does_nothing() {
        let mut s = FocusState::boot(false);
        let ev = s.on_peer_hotkey();
        assert_eq!((s.visible, s.focused), (false, false));
        assert!(!ev.yielded);
    }

    #[test]
    fn start_visible_then_own_hotkey_focuses_instead_of_hiding() {
        let mut s = FocusState::boot(true);
        s.on_own_hotkey();
        assert_eq!((s.visible, s.focused), (true, true));
    }

    #[test]
    fn hide_action_clears_both() {
        let mut s = FocusState::boot(false);
        s.on_own_hotkey();
        s.hide();
        assert_eq!((s.visible, s.focused), (false, false));
    }

    #[test]
    fn dpad_ignored_while_unfocused() {
        let mut s = FocusState::boot(false);
        assert!(!s.accepts_dpad());
        s.on_own_hotkey();
        assert!(s.accepts_dpad());
        s.on_peer_hotkey();
        assert!(!s.accepts_dpad());
        s.on_own_hotkey();
        assert!(s.accepts_dpad());
    }

    #[test]
    fn holding_combo_fires_once() {
        let (mut s, mut o, mut p) = (FocusState::boot(false), Edge::new(), Edge::new());
        let hud = Hud::MoonyDetect;
        let combo = BTN_R | BTN_RIGHT;
        assert!(frame(&mut s, &mut o, &mut p, hud, combo).own);
        assert!(!frame(&mut s, &mut o, &mut p, hud, combo).own);
        assert!(!frame(&mut s, &mut o, &mut p, hud, combo).own);
        assert_eq!((s.visible, s.focused), (true, true));
        frame(&mut s, &mut o, &mut p, hud, 0);
        assert!(frame(&mut s, &mut o, &mut p, hud, combo).own);
        assert_eq!((s.visible, s.focused), (false, false));
    }

    /// Simulate both plugins reading the same controller frames and assert that at most
    /// one HUD is focused after every frame, for every sequence of relevant inputs.
    #[test]
    fn two_huds_never_focused_together_exhaustive() {
        let inputs = [
            0,
            BTN_R | BTN_RIGHT,
            BTN_ZR | BTN_RIGHT,
            BTN_R | BTN_DOWN,
            BTN_R | BTN_ZR | BTN_DOWN,
            BTN_R | BTN_UP,
            ZL | BTN_ZR | BTN_DOWN,
            BTN_DOWN,
            BTN_RIGHT,
        ];
        let n = inputs.len();
        for mut code in 0..n.pow(6) {
            let mut seq = Vec::new();
            for _ in 0..6 {
                seq.push(inputs[code % n]);
                code /= n;
            }
            for (sv_m, sv_u) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut m = FocusState::boot(sv_m);
                let mut u = FocusState::boot(sv_u);
                let (mut mo, mut mp, mut uo, mut up) =
                    (Edge::new(), Edge::new(), Edge::new(), Edge::new());
                for &bits in &seq {
                    frame(&mut m, &mut mo, &mut mp, Hud::MoonyDetect, bits);
                    frame(&mut u, &mut uo, &mut up, Hud::SwitchUpdater, bits);
                    assert!(!(m.focused && u.focused), "both focused after {:?}", seq);
                    assert!(!m.focused || m.visible);
                    assert!(!u.focused || u.visible);
                }
            }
        }
    }

    #[test]
    fn both_can_be_visible_with_single_focus() {
        let mut m = FocusState::boot(false);
        let mut u = FocusState::boot(false);
        let (mut mo, mut mp, mut uo, mut up) = (Edge::new(), Edge::new(), Edge::new(), Edge::new());
        let mut step = |bits: u64, m: &mut FocusState, u: &mut FocusState| {
            frame(m, &mut mo, &mut mp, Hud::MoonyDetect, bits);
            frame(u, &mut uo, &mut up, Hud::SwitchUpdater, bits);
        };
        macro_rules! press {
            ($bits:expr) => {{
                step($bits, &mut m, &mut u);
                step(0, &mut m, &mut u);
            }};
        }
        press!(BTN_R | BTN_RIGHT); // open MoonyDetect, focused
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, true, false, false));
        press!(BTN_R | BTN_DOWN); // open Updater HUD: Moony yields, both visible
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, false, true, true));
        assert!(!m.accepts_dpad() && u.accepts_dpad());
        press!(BTN_R | BTN_RIGHT); // Moony takes focus back, Updater yields
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, true, true, false));
        press!(BTN_UP); // lone D-Pad does not change focus
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, true, true, false));
        press!(BTN_R | BTN_UP); // Ultimate Latency combo changes nothing
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, true, true, false));
        press!(ZL | BTN_ZR | BTN_DOWN); // Ultrahand combo changes nothing
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, true, true, false));
        press!(BTN_R | BTN_RIGHT); // hide MoonyDetect; Updater stays visible, unfocused
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (false, false, true, false));
        press!(BTN_R | BTN_DOWN); // Updater takes focus
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (false, false, true, true));
        u.hide(); // hold Left hides the Updater HUD
        assert_eq!((u.visible, u.focused), (false, false));
    }
}
