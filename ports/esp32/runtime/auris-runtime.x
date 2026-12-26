/* The memory map of a program that the Auris bootloader starts. The bootloader copies the
   parts in RAM and maps the parts in flash, so nothing here is copied a second time. */
ENTRY(_start)
EXTERN(auris_vectors)

MEMORY
{
  vectors   (RX) : ORIGIN = 0x40080000, LENGTH = 1K
  iram      (RX) : ORIGIN = 0x40080400, LENGTH = 127K
  /* The 64 KiB below belong to the Bluetooth controller, and the 8 KiB below that to the ROM. */
  main_data (RW) : ORIGIN = 0x3FFC0000, LENGTH = 128K
  /* The ROM's data and stacks for both cores sit between the two data regions. */
  upper     (RW) : ORIGIN = 0x3FFE7E30, LENGTH = 0x181D0
  /* The program file has 32 bytes of headers in front of the first segment, and flash is
     mapped in whole pages, so both start 32 bytes into a page. */
  constants (R)  : ORIGIN = 0x3F400020, LENGTH = 4M - 0x20
  code      (RX) : ORIGIN = 0x400D0020, LENGTH = 3264K - 0x20
}

SECTIONS
{
  .vectors : { KEEP(*(.vectors)) } > vectors

  /* Code that must run while flash cannot be read. */
  .iram : ALIGN(4)
  {
    _iram_start = .;
    *(.rwtext.literal .rwtext.literal.* .rwtext.*.literal .literal.rwtext .literal.rwtext.*)
    *(.rwtext .rwtext.*)
    . = ALIGN(4);
    _iram_end = .;
  } > iram

  .data : ALIGN(4)
  {
    *(.data .data.* .sdata .sdata.*)
    . = ALIGN(4);
  } > main_data

  .bss (NOLOAD) : ALIGN(4)
  {
    _bss_start = .;
    *(.bss .bss.* .sbss .sbss.* COMMON)
    . = ALIGN(4);
    _bss_end = .;
  } > main_data

  /* For large buffers: never cleared, and the bootloader loads nothing here. */
  .upper (NOLOAD) : ALIGN(4)
  {
    *(.upper .upper.*)
    . = ALIGN(4);
    _upper_end = .;
  } > upper

  .rodata : ALIGN(4)
  {
    *(.rodata .rodata.* .srodata .srodata.*)
    . = ALIGN(4);
  } > constants

  /* Each function keeps its literals close by, because an instruction reaches only 256 KiB. */
  .text : ALIGN(4)
  {
    *(.literal .text .literal.* .text.*)
    . = ALIGN(4);
  } > code

  /DISCARD/ : { *(.eh_frame .eh_frame.* .eh_frame_hdr .gcc_except_table .gcc_except_table.*) }
}

/* The stack takes what is left of the main data RAM and grows down from its end. */
_stack_top = ORIGIN(main_data) + LENGTH(main_data);
ASSERT(_stack_top - _bss_end >= 8K, "less than 8 KiB of the main data RAM is left for the stack");

/* Exceptions are reported on the 11 KiB stack that the ROM and the bootloader used. It is
   idle by now, and it still works when the program has ruined its own. */
_fault_stack_top = 0x3FFE3F20;

/* The ROM's copies. In instruction RAM, which only accepts whole words, they work only with an
   aligned destination and a length that is a multiple of 4. */
memcmp = 0x4000c260;
memcpy = 0x4000c2c8;
memmove = 0x4000c3c0;
memset = 0x4000c44c;
