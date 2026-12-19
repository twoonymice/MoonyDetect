//! Monotonic high-resolution Switch hardware clock via `nn::os::GetSystemTick`.

extern "C" {
    #[link_name = "\u{1}_ZN2nn2os22GetSystemTickFrequencyEv"]
    fn get_system_tick_frequency() -> u64;
}

#[inline]
pub fn now_ticks() -> u64 {
    unsafe { skyline::nn::os::GetSystemTick() }
}

#[inline]
pub fn tick_frequency() -> u64 {
    unsafe { get_system_tick_frequency() }
}

/// Monotonic time in seconds as `f64`, suitable for `moonydetect_core::Monitor`.
#[inline]
pub fn now_secs() -> f64 {
    let freq = tick_frequency();
    if freq == 0 {
        return 0.0;
    }
    now_ticks() as f64 / freq as f64
}
