/* Use this script instead of the HAL's linkall.x. It is the same, except that the kernel
   runs from RAM. From flash, one critical section could wait for many cache misses, which
   take microseconds each. */
INCLUDE "esp_hal_config.x"
INCLUDE "memory.x"
INCLUDE "alias.x"

SECTIONS
{
  .rwtext.auris_kernel : ALIGN(4)
  {
    *(.literal.*auris_kernel* .literal.auris_port_*)
    *(.text.*auris_kernel* .text.auris_port_*)
    . = ALIGN(4);
  } > RWTEXT
}

INCLUDE "esp32.x"
INCLUDE "hal-defaults.x"
INCLUDE "esp_idf_boot.x"
