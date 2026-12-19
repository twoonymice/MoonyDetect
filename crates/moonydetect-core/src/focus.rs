//! Directional hotkeys, single-focus switching, and conflict-free Ultimate Latency
//! D-Pad focus gate shared between MoonyDetect (top-right) and Switch Updater HUD
//! (bottom-left).
//!
//! Pure Rust with no Switch dependencies so hotkey matching, focus/visibility transitions,
//! D-Pad masking, and single-hook hub coordination can be unit-tested on the host.
//!
//! Hotkeys (exact match on digital buttons; stick direction bits are ignored):
//! - MoonyDetect:        R + D-Pad Right  (Pro/Joy-Con), ZR + D-Pad Right (GameCube R),
//!                       or R + ZR + D-Pad Right.
//! - Switch Updater HUD: R + D-Pad Down, ZR + D-Pad Down, or R + ZR + D-Pad Down.
//! - Ultimate Latency:   R + D-Pad Up (or ZR + D-Pad Up) and L + R + D-Pad Right
//!                       (or ZL + ZR + D-Pad Right) yield focus from both of our HUDs
//!                       back to owner 0 (Ultimate Latency / Smash) while keeping our
//!                       HUDs visible.
//! - ZL + ZR + D-Pad Down is not used (it is Ultrahand's default combo).

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Digital buttons only: bits 0..=15 (drops analog-stick direction bits).
pub const DIGITAL_MASK: u64 = 0xFFFF;

pub const BTN_A: u64 = 1 << 0;
pub const BTN_B: u64 = 1 << 1;
pub const BTN_L: u64 = 1 << 6;
pub const BTN_R: u64 = 1 << 7;
pub const BTN_ZL: u64 = 1 << 8;
pub const BTN_ZR: u64 = 1 << 9;
pub const BTN_LEFT: u64 = 1 << 12;
pub const BTN_UP: u64 = 1 << 13;
pub const BTN_RIGHT: u64 = 1 << 14;
pub const BTN_DOWN: u64 = 1 << 15;

/// All 4 D-Pad direction bits (0xF000).
pub const DPAD_MASK: u64 = BTN_LEFT | BTN_UP | BTN_RIGHT | BTN_DOWN;

/// Shared FocusHub owner IDs.
pub const OWNER_NONE: u32 = 0;
pub const OWNER_MOONYDETECT: u32 = 1;
pub const OWNER_SWITCH_UPDATER: u32 = 2;

/// Shared FocusHub C ABI magic ('MOON') and version.
pub const FOCUS_HUB_MAGIC: u32 = 0x4D4F_4F4E;
pub const FOCUS_HUB_VERSION: u32 = 1;

/// Shared cross-plugin coordination block exported via a distinct C symbol per plugin
/// (moony_focus_hub_moonydetect_v1 / moony_focus_hub_updater_v1).
///
/// The first plugin to initialize claims hook_installed = true and installs the single
/// set of nn::hid::GetNpadState* hooks. If the sibling plugin loads afterward, it looks
/// up the sibling symbol via nn::ro::LookupSymbol, sees hook_installed == true, and
/// shares this struct without installing a second hook.
#[repr(C)]
pub struct FocusHub {
    pub magic: u32,
    pub version: u32,
    /// 0 = none (Ultimate Latency / Smash), 1 = MoonyDetect, 2 = Switch Updater HUD.
    pub owner: AtomicU32,
    /// Latest raw unmasked digital button snapshot polled by our HUDs.
    pub raw_buttons: AtomicU64,
    /// True once the single nn::hid::GetNpadState* hook set is installed.
    pub hook_installed: AtomicBool,
    /// Nesting depth while our own HUDs poll raw controller state via ninput.
    /// While > 0, the nn::hid hook passes buttons through unmasked.
    pub bypass_depth: AtomicU32,
}

impl FocusHub {
    pub const fn new() -> Self {
        Self {
            magic: FOCUS_HUB_MAGIC,
            version: FOCUS_HUB_VERSION,
            owner: AtomicU32::new(OWNER_NONE),
            raw_buttons: AtomicU64::new(0),
            hook_installed: AtomicBool::new(false),
            bypass_depth: AtomicU32::new(0),
        }
    }

    pub fn is_valid(&self) -> bool {
        self.magic == FOCUS_HUB_MAGIC && self.version == FOCUS_HUB_VERSION
    }

    /// Coordinate single-hook ownership between local and an optional sibling hub
    /// discovered via nn::ro::LookupSymbol.
    ///
    /// Returns (active_hub, should_install_hooks):
    /// - If sibling is valid and already has hook_installed == true, returns
    ///   (sibling, false) so no duplicate nn::hid hook is installed.
    /// - Otherwise atomically claims local.hook_installed and returns (local, claimed).
    ///
    /// # Safety
    /// If sibling is Some(ptr) and non-null, ptr must point to a valid, 'static
    /// FocusHub struct exported by the sibling plugin.
    pub unsafe fn coordinate(
        local: &'static FocusHub,
        sibling: Option<*const FocusHub>,
    ) -> (&'static FocusHub, bool) {
        if let Some(ptr) = sibling {
            if !ptr.is_null() {
                let sib = &*ptr;
                if sib.is_valid() && sib.hook_installed.load(Ordering::Acquire) {
                    return (sib, false);
                }
            }
        }
        let claimed = local
            .hook_installed
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        (local, claimed)
    }

    /// Synchronize owner with this HUD's focus state:
    /// - focused == true: stores my_owner as active owner.
    /// - focused == false: clears owner to OWNER_NONE ONLY if owner == my_owner,
    ///   so yielding focus to a peer HUD never clobbers the peer's claim regardless of
    ///   ImGui frame callback order.
    pub fn sync_owner(&self, my_owner: u32, focused: bool) {
        if focused {
            self.owner.store(my_owner, Ordering::Release);
        } else {
            let _ = self.owner.compare_exchange(
                my_owner,
                OWNER_NONE,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }

    /// Filter raw NpadState.Buttons for an external caller (libultimate_latency.nro
    /// or Smash). While bypass_depth > 0 (our own HUD polling ninput), passes all
    /// buttons through unmasked.
    pub fn filter_for_caller(&self, buttons: u64) -> u64 {
        if self.bypass_depth.load(Ordering::Acquire) > 0 {
            return buttons;
        }
        let owner = self.owner.load(Ordering::Acquire);
        filter_npad_buttons(owner, buttons)
    }
}

/// Returns true when an external caller's NpadState.Buttons should have its 4 D-Pad
/// bits (0xF000) masked out.
///
/// Masks ONLY when:
/// - owner != OWNER_NONE (MoonyDetect or Switch Updater HUD is currently [ACTIVE]), AND
/// - buttons & DIGITAL_MASK contains ONLY D-Pad direction bits (no L/R/ZL/ZR/A/B/X/Y/+/-).
///
/// Any combo (R + D-Pad Up, L + R + D-Pad Right, R + D-Pad Right, R + D-Pad Down,
/// etc.) or any input when owner == OWNER_NONE passes through 100% untouched.
pub const fn should_mask_dpad(owner: u32, buttons: u64) -> bool {
    if owner == OWNER_NONE {
        return false;
    }
    let digital = buttons & DIGITAL_MASK;
    digital != 0 && (digital & !DPAD_MASK) == 0
}

/// Applies the D-Pad focus gate to a raw NpadState.Buttons bitfield, preserving
/// analog-stick direction bits and all non-D-Pad digital buttons.
pub const fn filter_npad_buttons(owner: u32, buttons: u64) -> u64 {
    if should_mask_dpad(owner, buttons) {
        buttons & !DPAD_MASK
    } else {
        buttons
    }
}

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

    /// Shared FocusHub owner ID for this HUD.
    pub const fn owner_id(self) -> u32 {
        match self {
            Hud::MoonyDetect => OWNER_MOONYDETECT,
            Hud::SwitchUpdater => OWNER_SWITCH_UPDATER,
        }
    }
}

/// True when bits is exactly (R and/or ZR) + dir, with no other digital button held.
pub fn shoulder_dir_held(bits: u64, dir: u64) -> bool {
    let b = bits & DIGITAL_MASK;
    let shoulders = b & (BTN_R | BTN_ZR);
    let rest = b & !(BTN_R | BTN_ZR);
    shoulders != 0 && rest == dir
}

/// True when bits is one of Ultimate Latency's overlay combos:
/// - R + D-Pad Up (or ZR + D-Pad Up / R + ZR + D-Pad Up), OR
/// - L + R + D-Pad Right (or any left-shoulder L|ZL + right-shoulder R|ZR + D-Pad Right).
///
/// Does not match MoonyDetect's R + D-Pad Right (no left shoulder) or Ultrahand's
/// ZL + ZR + D-Pad Down (different D-Pad direction).
pub fn latency_hotkey_held(bits: u64) -> bool {
    if shoulder_dir_held(bits, BTN_UP) {
        return true;
    }
    let b = bits & DIGITAL_MASK;
    let left_sh = b & (BTN_L | BTN_ZL);
    let right_sh = b & (BTN_R | BTN_ZR);
    let rest = b & !(BTN_L | BTN_ZL | BTN_R | BTN_ZR);
    left_sh != 0 && right_sh != 0 && rest == BTN_RIGHT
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
    /// True only on the frame held becomes true.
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
    /// Peer hotkey (or Ultimate Latency combo) was just pressed.
    pub peer: bool,
    /// Ultimate Latency combo was just pressed.
    pub latency: bool,
    /// The HUD became visible on this frame (reload data / reset scroll).
    pub just_shown: bool,
    /// Visibility or focus changed on this frame (cancel any hold in progress).
    pub changed: bool,
    /// Focus was yielded to the peer or Ultimate Latency on this frame.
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
        let mut ev = Events { own: true, changed: true, ..Events::default() };
        if !self.visible {
            self.visible = true;
            self.focused = true;
            ev.just_shown = true;
        } else if !self.focused {
            self.focused = true;
        } else {
            self.visible = false;
            self.focused = false;
        }
        ev
    }

    /// Peer hotkey or Ultimate Latency combo just pressed: keep visibility unchanged,
    /// but yield D-Pad focus.
    pub fn on_peer_hotkey(&mut self) -> Events {
        let mut ev = Events { peer: true, ..Events::default() };
        if self.focused {
            self.focused = false;
            ev.changed = true;
            ev.yielded = true;
        }
        ev
    }

    /// Hide explicitly (e.g. hold D-Pad Left on the Switch Updater HUD).
    pub fn hide(&mut self) {
        self.visible = false;
        self.focused = false;
    }

    /// Apply one frame's rising edges.
    pub fn apply(&mut self, own: bool, peer: bool) -> Events {
        self.apply_with_latency(own, peer, false)
    }

    /// Apply one frame's rising edges including Ultimate Latency yield combos.
    pub fn apply_with_latency(&mut self, own: bool, peer: bool, latency: bool) -> Events {
        if own {
            self.on_own_hotkey()
        } else if peer || latency {
            let mut ev = self.on_peer_hotkey();
            ev.latency = latency;
            ev
        } else {
            Events::default()
        }
    }
}

/// Convenience helper for simulations/tests: feed raw button bits for one frame.
pub fn frame(
    state: &mut FocusState,
    own_edge: &mut Edge,
    peer_edge: &mut Edge,
    hud: Hud,
    bits: u64,
) -> Events {
    let own = own_edge.just_pressed(shoulder_dir_held(bits, hud.own_dir()));
    let peer = peer_edge.just_pressed(shoulder_dir_held(bits, hud.peer_dir()));
    let latency = latency_hotkey_held(bits);
    state.apply_with_latency(own, peer, latency)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STICK_L_UP: u64 = 1 << 17;
    const ZL: u64 = BTN_ZL;

    #[test]
    fn hotkeys_match_r_zr_and_ignore_sticks() {
        assert!(shoulder_dir_held(BTN_R | BTN_RIGHT, BTN_RIGHT));
        assert!(shoulder_dir_held(BTN_ZR | BTN_RIGHT, BTN_RIGHT));
        assert!(shoulder_dir_held(BTN_R | BTN_ZR | BTN_RIGHT, BTN_RIGHT));
        assert!(shoulder_dir_held(BTN_R | BTN_RIGHT | STICK_L_UP, BTN_RIGHT));

        assert!(shoulder_dir_held(BTN_R | BTN_DOWN, BTN_DOWN));
        assert!(shoulder_dir_held(BTN_ZR | BTN_DOWN, BTN_DOWN));
        assert!(shoulder_dir_held(BTN_R | BTN_ZR | BTN_DOWN, BTN_DOWN));

        // Ultimate Latency R+Up and Ultrahand ZL+ZR+Down must not trigger our own/peer hotkeys.
        assert!(!shoulder_dir_held(BTN_R | BTN_UP, BTN_RIGHT));
        assert!(!shoulder_dir_held(BTN_R | BTN_UP, BTN_DOWN));
        assert!(!shoulder_dir_held(ZL | BTN_ZR | BTN_DOWN, BTN_DOWN));
        assert!(!shoulder_dir_held(BTN_L | BTN_R | BTN_RIGHT, BTN_RIGHT));
        // Extra digital buttons or lone D-Pad must not match.
        assert!(!shoulder_dir_held(BTN_R | BTN_RIGHT | BTN_B, BTN_RIGHT));
        assert!(!shoulder_dir_held(BTN_RIGHT, BTN_RIGHT));
        assert!(!shoulder_dir_held(BTN_R, BTN_RIGHT));
    }

    #[test]
    fn latency_hotkeys_match_r_up_and_lr_right() {
        assert!(latency_hotkey_held(BTN_R | BTN_UP));
        assert!(latency_hotkey_held(BTN_ZR | BTN_UP));
        assert!(latency_hotkey_held(BTN_R | BTN_ZR | BTN_UP));
        assert!(latency_hotkey_held(BTN_L | BTN_R | BTN_RIGHT));
        assert!(latency_hotkey_held(BTN_ZL | BTN_ZR | BTN_RIGHT));
        assert!(latency_hotkey_held(BTN_L | BTN_R | BTN_RIGHT | STICK_L_UP));

        // Must NOT match our HUD hotkeys, Ultrahand, or lone D-Pad.
        assert!(!latency_hotkey_held(BTN_R | BTN_RIGHT));
        assert!(!latency_hotkey_held(BTN_R | BTN_DOWN));
        assert!(!latency_hotkey_held(ZL | BTN_ZR | BTN_DOWN));
        assert!(!latency_hotkey_held(BTN_UP));
        assert!(!latency_hotkey_held(BTN_RIGHT));
    }

    #[test]
    fn dpad_masking_only_masks_lone_dpad_when_owned() {
        // Owner == 0 (Ultimate Latency / Smash): everything passes through untouched.
        for &b in &[BTN_UP, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_UP | BTN_RIGHT, BTN_R | BTN_UP] {
            assert!(!should_mask_dpad(OWNER_NONE, b));
            assert_eq!(filter_npad_buttons(OWNER_NONE, b), b);
        }

        // Owner == 1 (MoonyDetect) or 2 (Switch Updater HUD): lone D-Pad is masked.
        for owner in [OWNER_MOONYDETECT, OWNER_SWITCH_UPDATER] {
            for &d in &[BTN_UP, BTN_DOWN, BTN_LEFT, BTN_RIGHT, BTN_UP | BTN_LEFT] {
                assert!(should_mask_dpad(owner, d));
                assert_eq!(filter_npad_buttons(owner, d), 0);
                // Stick drift bits are preserved while D-Pad bits are stripped.
                assert_eq!(filter_npad_buttons(owner, d | STICK_L_UP), STICK_L_UP);
            }

            // Combos MUST pass through untouched so Ultimate Latency & HUD hotkeys work!
            for &combo in &[
                BTN_R | BTN_UP,
                BTN_ZR | BTN_UP,
                BTN_L | BTN_R | BTN_RIGHT,
                BTN_R | BTN_RIGHT,
                BTN_R | BTN_DOWN,
                ZL | BTN_ZR | BTN_DOWN,
                BTN_A | BTN_UP,
                BTN_A,
                0,
            ] {
                assert!(!should_mask_dpad(owner, combo));
                assert_eq!(filter_npad_buttons(owner, combo), combo);
            }
        }
    }

    #[test]
    fn latency_combos_yield_focus_and_release_hub_owner() {
        let hub = FocusHub::new();

        for (hud, own_combo, lat_combo) in [
            (Hud::MoonyDetect, BTN_R | BTN_RIGHT, BTN_R | BTN_UP),
            (Hud::MoonyDetect, BTN_R | BTN_RIGHT, BTN_L | BTN_R | BTN_RIGHT),
            (Hud::SwitchUpdater, BTN_R | BTN_DOWN, BTN_R | BTN_UP),
            (Hud::SwitchUpdater, BTN_R | BTN_DOWN, BTN_L | BTN_R | BTN_RIGHT),
        ] {
            let mut s = FocusState::boot(false);
            let (mut o, mut p) = (Edge::new(), Edge::new());

            // Open and focus our HUD -> hub owner becomes our HUD.
            frame(&mut s, &mut o, &mut p, hud, own_combo);
            hub.sync_owner(hud.owner_id(), s.focused);
            assert_eq!((s.visible, s.focused), (true, true));
            assert_eq!(hub.owner.load(Ordering::Acquire), hud.owner_id());
            assert_eq!(hub.filter_for_caller(BTN_UP), 0);

            // Release buttons, then press Ultimate Latency combo -> yields focus, stays visible, owner -> 0!
            frame(&mut s, &mut o, &mut p, hud, 0);
            let ev = frame(&mut s, &mut o, &mut p, hud, lat_combo);
            hub.sync_owner(hud.owner_id(), s.focused);
            assert!(ev.yielded);
            assert!(ev.latency);
            assert_eq!((s.visible, s.focused), (true, false));
            assert_eq!(hub.owner.load(Ordering::Acquire), OWNER_NONE);
            // Ultimate Latency now receives lone D-Pad again!
            assert_eq!(hub.filter_for_caller(BTN_UP), BTN_UP);
        }
    }

    #[test]
    fn single_hook_coordination_prevents_double_hooking() {
        static HUB_A: FocusHub = FocusHub::new();
        static HUB_B: FocusHub = FocusHub::new();

        HUB_A.hook_installed.store(false, Ordering::SeqCst);
        HUB_A.owner.store(OWNER_NONE, Ordering::SeqCst);
        HUB_B.hook_installed.store(false, Ordering::SeqCst);
        HUB_B.owner.store(OWNER_NONE, Ordering::SeqCst);

        // Plugin A loads first: no sibling yet -> claims hook on HUB_A.
        let (active_a, install_a) = unsafe { FocusHub::coordinate(&HUB_A, None) };
        assert!(install_a);
        assert!(core::ptr::eq(active_a, &HUB_A));
        assert!(HUB_A.hook_installed.load(Ordering::Acquire));

        // Plugin B loads second: finds HUB_A via symbol lookup -> adopts HUB_A, NO second hook!
        let (active_b, install_b) =
            unsafe { FocusHub::coordinate(&HUB_B, Some(&HUB_A as *const FocusHub)) };
        assert!(!install_b);
        assert!(core::ptr::eq(active_b, &HUB_A));
        assert!(!HUB_B.hook_installed.load(Ordering::Acquire));

        // Both plugins share HUB_A: Plugin B claims focus -> Plugin A's single hook masks D-Pad!
        active_b.sync_owner(OWNER_SWITCH_UPDATER, true);
        assert_eq!(active_a.owner.load(Ordering::Acquire), OWNER_SWITCH_UPDATER);
        assert_eq!(active_a.filter_for_caller(BTN_DOWN), 0);

        // Plugin A yielding does NOT clobber Plugin B's owner claim!
        active_a.sync_owner(OWNER_MOONYDETECT, false);
        assert_eq!(active_a.owner.load(Ordering::Acquire), OWNER_SWITCH_UPDATER);

        // Bypass depth lets our own HUD poll raw unmasked buttons.
        active_b.bypass_depth.fetch_add(1, Ordering::AcqRel);
        assert_eq!(active_a.filter_for_caller(BTN_DOWN), BTN_DOWN);
        active_b.bypass_depth.fetch_sub(1, Ordering::AcqRel);
        assert_eq!(active_a.filter_for_caller(BTN_DOWN), 0);

        // Plugin B releases focus -> owner returns to 0 (Ultimate Latency).
        active_b.sync_owner(OWNER_SWITCH_UPDATER, false);
        assert_eq!(active_a.owner.load(Ordering::Acquire), OWNER_NONE);
        assert_eq!(active_a.filter_for_caller(BTN_DOWN), BTN_DOWN);
    }

    #[test]
    fn own_hotkey_cycle_hidden_focused_hidden() {
        let mut s = FocusState::boot(false);
        let ev1 = s.on_own_hotkey();
        assert_eq!((s.visible, s.focused), (true, true));
        assert!(ev1.just_shown && ev1.changed);

        let ev2 = s.on_own_hotkey();
        assert_eq!((s.visible, s.focused), (false, false));
        assert!(!ev2.just_shown && ev2.changed);
    }

    #[test]
    fn peer_hotkey_yields_focus_but_keeps_visible_then_own_refocuses() {
        let mut s = FocusState::boot(false);
        s.on_own_hotkey();
        let ev = s.on_peer_hotkey();
        assert_eq!((s.visible, s.focused), (true, false));
        assert!(ev.yielded && ev.changed);

        let ev2 = s.on_own_hotkey();
        assert_eq!((s.visible, s.focused), (true, true));
        assert!(!ev2.just_shown && ev2.changed);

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
            BTN_L | BTN_R | BTN_RIGHT,
            ZL | BTN_ZR | BTN_DOWN,
            BTN_DOWN,
        ];
        let n = inputs.len();
        for mut code in 0..n.pow(5) {
            let mut seq = Vec::new();
            for _ in 0..5 {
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
        press!(ZL | BTN_ZR | BTN_DOWN); // Ultrahand combo changes nothing
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, true, true, false));
        press!(BTN_R | BTN_UP); // Ultimate Latency combo yields focus while keeping both visible!
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, false, true, false));
        press!(BTN_R | BTN_RIGHT); // Moony re-focuses
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (true, true, true, false));
        press!(BTN_R | BTN_RIGHT); // hide MoonyDetect; Updater stays visible, unfocused
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (false, false, true, false));
        press!(BTN_R | BTN_DOWN); // Updater takes focus
        assert_eq!((m.visible, m.focused, u.visible, u.focused), (false, false, true, true));
        u.hide(); // hold Left hides the Updater HUD
        assert_eq!((u.visible, u.focused), (false, false));
    }
}
