.global enable_interrupt_routing
enable_interrupt_routing:
  mrs x0, hcr_el2
  orr x0, x0, #16
  msr hcr_el2, x0
  isb
  ret

.global enable_interrupts
enable_interrupts:
  msr daifclr, #2
  isb
  ret

.global disable_interrupts
disable_interrupts:
  msr daifset, #2
  isb
  ret
