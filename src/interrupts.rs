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
