/* The script for programs with the kernel. The kernel runs from RAM: from flash, one critical
   section could wait for many cache misses, which take microseconds each. */
INCLUDE "auris-memory.x"

/* First, because the last script would put this code in flash. */
SECTIONS
{
  .iram.kernel : ALIGN(4)
  {
    *(.literal.*auris_kernel* .literal.auris_port_*)
    *(.text.*auris_kernel* .text.auris_port_*)
    . = ALIGN(4);
  } > iram
}

INCLUDE "auris-sections.x"
