#[derive(Clone)]
pub struct InterruptDesc {
    kind: InterruptKind,
    number: u32,
    trigger_kind: InterruptTriggerKind,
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
