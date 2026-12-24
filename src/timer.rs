use crate::interrupts::InterruptDesc;
use crate::platform::PLATFORM;

// NOTE: Hardcoded to every 1ms (timer frequency for virt QEMU board is
// 62500000). TODO: Derive from timer frequency.
const TIMER_VALUE: u64 = 62500;

#[derive(Clone)]
pub struct TimerDesc {
    pub interrupts: TimerInterrupts,
}

// https://www.kernel.org/doc/Documentation/devicetree/bindings/timer/arm%2Carch_timer.yaml
#[derive(Clone)]
pub struct TimerInterrupts {
    pub sec_phys: Option<InterruptDesc>, // EL1 secure physical timer irq, if EL3 is implemented.
    pub phys: InterruptDesc,             // EL1 non-secure physical timer irq.
    pub virt: InterruptDesc,             // EL1 virtual timer irq.
    pub hyp_phys: Option<InterruptDesc>, // EL2 physical timer irq, if EL2 is implemented.
    pub hyp_virt: Option<InterruptDesc>, // EL2 virtual timer irq, if FEAT_VHE is implemented.
}

unsafe extern "C" {
    // TODO: Make private.
    pub fn read_cntpct_el0() -> u64;
    pub fn read_cnthp_ctl_el2() -> u64;
    pub fn write_cnthp_ctl_el2(val: u64);
    pub fn write_cnthp_tval_el2(val: u64);
}

pub fn init_timer() -> Result<(), ()> {
    let platform = PLATFORM.get().unwrap();
    // Fail if we somehow didn't get a timer from the DTB.
    let timer = platform.timer.as_ref().ok_or(())?;

    reset_timer();

    // ENABLE = 1.
    // IMASK = 0.
    let reg = 1;
    unsafe {
        write_cnthp_ctl_el2(reg);
    };

    Ok(())
}

pub fn reset_timer() {
    unsafe {
        write_cnthp_tval_el2(TIMER_VALUE);
    }
}
