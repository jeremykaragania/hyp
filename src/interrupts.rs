use crate::device::{DEVICES, InitializedDevice};
use crate::drivers::gic::Gic;
use crate::timer::reset_timer;

unsafe extern "C" {
    pub fn enable_interrupt_routing();
    pub fn enable_interrupts();
    pub fn disable_interrupts();
}

#[derive(Clone)]
pub struct InterruptDesc {
    pub kind: InterruptKind,
    pub number: u32,
    pub trigger_kind: InterruptTriggerKind,
}

#[derive(Clone)]
pub enum InterruptKind {
    Spi,
    Ppi,
}

#[derive(Clone)]
pub enum InterruptTriggerKind {
    LowToHighEdgeTriggered,
    HighToLowEdgeTriggered,
    ActiveHighLevelSensitive,
    ActiveLowLevelSensitive,
}

pub fn init_interrupts() {
    unsafe {
        enable_interrupt_routing();
        enable_interrupts();
    }
}

#[unsafe(no_mangle)]
pub fn handle_interrupt() {
    let gic = DEVICES
        .get()
        .unwrap()
        .iter()
        .find_map(|(_, d)| match d {
            InitializedDevice::Gic(lock) => Some(lock),
            _ => None,
        })
        .unwrap()
        .lock();

    let iar = gic.read_iar();
    let interrupt_id = Gic::interrupt_id_from_iar(iar);

    match interrupt_id {
        // TODO: Don't hard code. Just for testing.
        // NOTE: This is a timer interrupt ID (apparently).
        26 => unsafe {
            reset_timer();
        },
        _ => {
            todo!();
        }
    }

    gic.write_eoir(iar);
}
