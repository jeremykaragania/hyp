use crate::interrupts::InterruptDesc;

struct TimerDesc {
    interrupts: TimerInterrupts,
}

// https://www.kernel.org/doc/Documentation/devicetree/bindings/timer/arm%2Carch_timer.txt
struct TimerInterrupts {
    secure: InterruptDesc,
    non_secure: InterruptDesc,
    // They shouldn't be greedy and reserve the `virtual` keyword.
    virt: InterruptDesc,
    hypervisor: InterruptDesc,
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
