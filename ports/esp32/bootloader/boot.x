/* The bootloader lives where firmware never loads anything: the second core's cache RAM
   for code, and the far end of data RAM. Its stack is the one the ROM already set up. */
ENTRY(_start)

MEMORY
{
  code (RX) : ORIGIN = 0x40078000, LENGTH = 32K
  data (RW) : ORIGIN = 0x3FFF0000, LENGTH = 16K
}

SECTIONS
{
  .text : ALIGN(4)
  {
    *(.literal .literal.* .rwtext.*.literal .rwtext.literal.*)
    *(.text .text.* .rwtext .rwtext.*)
    . = ALIGN(4);
  } > code

  .data : ALIGN(4)
  {
    /* The number of the bootloader comes first, where `image::bootloader_number` looks for it. */
    KEEP(*(.auris.number))
    /* Nothing, or the key of signed start, where `image::start_key` looks for it. */
    KEEP(*(.auris.start_key))
    *(.rodata .rodata.* .srodata .srodata.*)
    *(.data .data.* .sdata .sdata.*)
    . = ALIGN(4);
  } > data

  .bss (NOLOAD) : ALIGN(4)
  {
    _bss_start = .;
    *(.bss .bss.* .sbss .sbss.* COMMON)
    . = ALIGN(4);
    _bss_end = .;
  } > data

  /DISCARD/ : { *(.eh_frame .eh_frame.* .eh_frame_hdr .gcc_except_table .gcc_except_table.*) }
}

/* The ROM's copies. In instruction RAM, which only accepts whole words, they work only with an
   aligned destination and a length that is a multiple of 4. */
memcmp = 0x4000c260;
memcpy = 0x4000c2c8;
memmove = 0x4000c3c0;
memset = 0x4000c44c;
