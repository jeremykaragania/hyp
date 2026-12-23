.section .text

.global read_cntpct_el0
read_cntpct_el0:
  mrs x0, cntpct_el0
  ret

.global read_cnthp_ctl_el2
read_cnthp_ctl_el2:
  mrs x0, cnthp_ctl_el2
  ret

.global write_cnthp_ctl_el2
write_cnthp_ctl_el2:
  msr cnthp_ctl_el2, x0
  ret

.global write_cnthp_tval_el2
write_cnthp_tval_el2:
  msr cnthp_tval_el2, x0
  ret
