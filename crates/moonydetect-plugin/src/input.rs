//! Controller hotkey polling and conflict-free shared Ultimate Latency D-Pad focus gate.
//!
//! Hooks the 6 nn::hid::GetNpadState* functions used by libultimate_latency.nro and ninput
//! ONCE across both MoonyDetect and Switch Updater HUD via nn::ro::LookupSymbol coordination.
//! When one of our HUDs has D-Pad focus (hub.owner != 0), lone D-Pad presses are masked from
//! external callers so Ultimate Latency's delay/profile controls are never moved accidentally.
//! All combos (R+Up, L+R+Right, R+Right, R+Down, etc.) and all input while unfocused pass
//! through 100% untouched.

use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};

use moonydetect_core::focus::{DIGITAL_MASK, FocusHub, Hud};

static LOCAL_HUB: FocusHub = FocusHub::new();
static ACTIVE_HUB: AtomicPtr<FocusHub> = AtomicPtr::new(core::ptr::null_mut());

#[no_mangle]
pub extern "C" fn moony_focus_hub_moonydetect_v1() -> *const FocusHub {
    &LOCAL_HUB as *const FocusHub
}

const SIBLING_HUB_SYMBOL: &[u8] = b"moony_focus_hub_updater_v1\0";

fn active_hub() -> &'static FocusHub {
    let ptr = ACTIVE_HUB.load(Ordering::Acquire);
    if ptr.is_null() {
        &LOCAL_HUB
    } else {
        unsafe { &*ptr }
    }
}

extern "C" {
    #[link_name = "\u{1}_ZN2nn3hid12GetNpadStateEPNS0_16NpadFullKeyStateERKj"]
    fn nn_hid_get_full_key_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32);

    #[link_name = "\u{1}_ZN2nn3hid12GetNpadStateEPNS0_17NpadHandheldStateERKj"]
    fn nn_hid_get_handheld_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32);

    #[link_name = "\u{1}_ZN2nn3hid12GetNpadStateEPNS0_11NpadGcStateERKj"]
    fn nn_hid_get_gc_state(state: *mut skyline::nn::hid::NpadGcState, id: *const u32);

    #[link_name = "\u{1}_ZN2nn3hid12GetNpadStateEPNS0_16NpadJoyDualStateERKj"]
    fn nn_hid_get_joy_dual_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32);

    #[link_name = "\u{1}_ZN2nn3hid12GetNpadStateEPNS0_16NpadJoyLeftStateERKj"]
    fn nn_hid_get_joy_left_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32);

    #[link_name = "\u{1}_ZN2nn3hid12GetNpadStateEPNS0_17NpadJoyRightStateERKj"]
    fn nn_hid_get_joy_right_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32);
}

#[skyline::hook(replace = nn_hid_get_full_key_state)]
unsafe fn hook_get_full_key_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32) {
    original!()(state, id);
    if !state.is_null() {
        (*state).Buttons = active_hub().filter_for_caller((*state).Buttons);
    }
}

#[skyline::hook(replace = nn_hid_get_handheld_state)]
unsafe fn hook_get_handheld_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32) {
    original!()(state, id);
    if !state.is_null() {
        (*state).Buttons = active_hub().filter_for_caller((*state).Buttons);
    }
}

#[skyline::hook(replace = nn_hid_get_gc_state)]
unsafe fn hook_get_gc_state(state: *mut skyline::nn::hid::NpadGcState, id: *const u32) {
    original!()(state, id);
    if !state.is_null() {
        (*state).Buttons = active_hub().filter_for_caller((*state).Buttons);
    }
}

#[skyline::hook(replace = nn_hid_get_joy_dual_state)]
unsafe fn hook_get_joy_dual_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32) {
    original!()(state, id);
    if !state.is_null() {
        (*state).Buttons = active_hub().filter_for_caller((*state).Buttons);
    }
}

#[skyline::hook(replace = nn_hid_get_joy_left_state)]
unsafe fn hook_get_joy_left_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32) {
    original!()(state, id);
    if !state.is_null() {
        (*state).Buttons = active_hub().filter_for_caller((*state).Buttons);
    }
}

#[skyline::hook(replace = nn_hid_get_joy_right_state)]
unsafe fn hook_get_joy_right_state(state: *mut skyline::nn::hid::NpadHandheldState, id: *const u32) {
    original!()(state, id);
    if !state.is_null() {
        (*state).Buttons = active_hub().filter_for_caller((*state).Buttons);
    }
}

unsafe fn lookup_sibling_hub() -> Option<*const FocusHub> {
    let mut addr: usize = 0;
    let rc = skyline::nn::ro::LookupSymbol(&mut addr, SIBLING_HUB_SYMBOL.as_ptr());
    if rc == 0 && addr != 0 {
        let getter: extern "C" fn() -> *const FocusHub = core::mem::transmute(addr);
        let ptr = getter();
        if !ptr.is_null() {
            return Some(ptr);
        }
    }
    None
}

/// Initialize the shared D-Pad focus gate. Installs the 6 nn::hid::GetNpadState* hooks
/// ONLY if the sibling overlay has not already installed them.
pub fn install_focus_gate() {
    unsafe {
        let sibling = lookup_sibling_hub();
        let (hub, should_install) = FocusHub::coordinate(&LOCAL_HUB, sibling);
        ACTIVE_HUB.store(hub as *const FocusHub as *mut FocusHub, Ordering::Release);
        if should_install {
            skyline::install_hooks!(
                hook_get_full_key_state,
                hook_get_handheld_state,
                hook_get_gc_state,
                hook_get_joy_dual_state,
                hook_get_joy_left_state,
                hook_get_joy_right_state,
            );
            println!("[moonydetect] Installed shared nn::hid D-Pad focus gate (6 GetNpadState hooks).");
        } else {
            println!("[moonydetect] Adopted sibling FocusHub (skipping duplicate nn::hid hooks).");
        }
    }
}

/// Keep the shared FocusHub owner synchronized with this HUD's focus state.
pub fn sync_focus_owner(focused: bool) {
    active_hub().sync_owner(Hud::MoonyDetect.owner_id(), focused);
}

struct BypassGuard<'a>(&'a FocusHub);
impl<'a> Drop for BypassGuard<'a> {
    fn drop(&mut self) {
        self.0.bypass_depth.fetch_sub(1, Ordering::AcqRel);
    }
}

fn poll_raw_digital_buttons() -> u64 {
    let hub = active_hub();
    hub.bypass_depth.fetch_add(1, Ordering::AcqRel);
    let _guard = BypassGuard(hub);
    let bits = ninput::any::combined_buttons().bits() & DIGITAL_MASK;
    hub.raw_buttons.store(bits, Ordering::Release);
    bits
}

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
        let bits = poll_raw_digital_buttons();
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

    pub fn own_hotkey_just_pressed(&self, slot: u32) -> bool {
        let held = moonydetect_core::focus::shoulder_dir_held(
            self.bits(),
            Hud::MoonyDetect.own_dir(),
        );
        self.edge(slot, held)
    }

    pub fn peer_hotkey_just_pressed(&self, slot: u32) -> bool {
        let held = moonydetect_core::focus::shoulder_dir_held(
            self.bits(),
            Hud::MoonyDetect.peer_dir(),
        );
        self.edge(slot, held)
    }

    pub fn latency_hotkey_just_pressed(&self, slot: u32) -> bool {
        let held = moonydetect_core::focus::latency_hotkey_held(self.bits());
        self.edge(slot, held)
    }
}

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
    /// non-D-Pad digital button (shoulders, +/-, A/B/X/Y ...) is held.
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
