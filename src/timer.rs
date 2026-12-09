use crate::interrupts::InterruptDesc;

pub struct TimerDesc {
    interrupts: TimerInterrupts,
}

// https://www.kernel.org/doc/Documentation/devicetree/bindings/timer/arm%2Carch_timer.yaml
struct TimerInterrupts {
    sec_phys: Option<InterruptDesc>, // EL1 secure physical timer irq, if EL3 is implemented.
    phys: InterruptDesc,             // EL1 non-secure physical timer irq.
    virt: InterruptDesc,             // EL1 virtual timer irq.
    hyp_phys: Option<InterruptDesc>, // EL2 physical timer irq, if EL2 is implemented.
    hyp_virt: Option<InterruptDesc>, // EL2 virtual timer irq, if FEAT_VHE is implemented.
}

unsafe extern "C" {
    fn read_cntpct_el0() -> u64;
    fn read_cntp_ctl_el0() -> u64;
    fn write_cntp_ctl_el0(val: u64);
    fn write_cntp_cval_el0(val: u64);
}

pub fn init_timer() {
    // ENABLE = 1.
    let reg = 1;
    unsafe {
        write_cntp_ctl_el0(reg);
    };
}
