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
