.section .vector_tables, "ax"

// EL1 vector table.
.global vector_table_el1
.balign 0x800
vector_table_el1:

// Current EL with SP0
sync_curr_sp0_el1:
b .

.balign 0x80
irq_curr_sp0_el1:
b .

.balign 0x80
fiq_curr_sp0_el1:
b .

.balign 0x80
serror_curr_sp0_el1:
b .

// Current EL with SPx.
.balign 0x80
sync_curr_sp1_el1:
b .

.balign 0x80
irq_curr_sp1_el1:
b .

.balign 0x80
fiq_curr_sp1_el1:
b .

.balign 0x80
serror_curr_sp1_el1:
b .

// Lower EL using AArch64.
.balign 0x80
sync_low_aarch64_el1:
b .

.balign 0x80
irq_low_aarch64_el1:
b .

.balign 0x80
fiq_low_aarch64_el1:
b .

.balign 0x80
serror_low_aarch64_el1:
b .

// Lower EL using AArch32.
.balign 0x80
sync_low_aarch32_el1:
b .

.balign 0x80
irq_low_aarch32_el1:
b .

.balign 0x80
fiq_low_aarch32_el1:
b .

.balign 0x80
serror_low_aarch32_el1:
b .

// EL2 vector table.
.global vector_table_el2
vector_table_el2:

// Current EL with SP0
sync_curr_sp0_el2:
b .

.balign 0x80
irq_curr_sp0_el2:
b .

.balign 0x80
fiq_curr_sp0_el2:
b .

.balign 0x80
serror_curr_sp0_el2:
b .

// Current EL with SPx.
.balign 0x80
sync_curr_sp2_el2:
b .

.balign 0x80
irq_curr_sp2_el2:
  // Preserve registers.
  sub sp, sp, #160
  stp x0, x1, [sp, #0]
  stp x2, x3, [sp, #16]
  stp x4, x5, [sp, #32]
  stp x6, x7, [sp, #48]
  stp x8, x9, [sp, #64]
  stp x10, x11, [sp, #80]
  stp x12, x13, [sp, #96]
  stp x14, x15, [sp, #112]
  stp x16, x17, [sp, #128]
  stp x18, x30, [sp, #144]

  bl handle_interrupt

  // Restore registers.
  ldp x18, x30, [sp, #144]
  ldp x16, x17, [sp, #128]
  ldp x14, x15, [sp, #112]
  ldp x12, x13, [sp, #96]
  ldp x10, x11, [sp, #80]
  ldp x8, x9, [sp, #64]
  ldp x6, x7, [sp, #48]
  ldp x4, x5, [sp, #32]
  ldp x2, x3, [sp, #16]
  ldp x0, x1, [sp, #0]

  add sp, sp, #160

  eret

.balign 0x80
fiq_curr_sp2_el2:
b .

.balign 0x80
serror_curr_sp2_el2:
b .

// Lower EL using AArch64.
.balign 0x80
sync_low_aarch64_el2:
b .

.balign 0x80
irq_low_aarch64_el2:
b .

.balign 0x80
fiq_low_aarch64_el2:
b .

.balign 0x80
serror_low_aarch64_el2:
b .

// Lower EL using AArch32.
.balign 0x80
sync_low_aarch32_el2:
b .

.balign 0x80
irq_low_aarch32_el2:
b .

.balign 0x80
fiq_low_aarch32_el2:
b .

.balign 0x80
serror_low_aarch32_el2:
b .

// EL2 vector table.
.global vector_table_el3
vector_table_el3:

// Current EL with SP0
sync_curr_sp0_el3:
b .

.balign 0x80
irq_curr_sp0_el3:
b .

.balign 0x80
fiq_curr_sp0_el3:
b .

.balign 0x80
serror_curr_sp0_el3:
b .

// Current EL with SPx.
.balign 0x80
sync_curr_sp3_el3:
b .

.balign 0x80
irq_curr_sp3_el3:
b .

.balign 0x80
fiq_curr_sp3_el3:
b .

.balign 0x80
serror_curr_sp3_el3:
b .

// Lower EL using AArch64.
.balign 0x80
sync_low_aarch64_el3:
b .

.balign 0x80
irq_low_aarch64_el3:
b .

.balign 0x80
fiq_low_aarch64_el3:
b .

.balign 0x80
serror_low_aarch64_el3:
b .

// Lower EL using AArch32.
.balign 0x80
sync_low_aarch32_el3:
b .

.balign 0x80
irq_low_aarch32_el3:
b .

.balign 0x80
fiq_low_aarch32_el3:
b .

.balign 0x80
serror_low_aarch32_el3:
b .
