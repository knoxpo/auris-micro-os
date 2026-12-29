/* Where the parts of a program go. The bootloader copies the parts in RAM and maps the parts in
   flash, so nothing here is copied a second time. */
SECTIONS
{
  .vectors : { KEEP(*(.vectors)) } > vectors

  /* Code that must run while flash cannot be read. */
  .iram : ALIGN(4)
  {
    _iram_start = .;
    *(.rwtext.literal .rwtext.literal.* .rwtext.*.literal .literal.rwtext .literal.rwtext.*)
    *(.rwtext .rwtext.*)
    /* Interrupt handlers of the closed radio libraries, with their literals, and what they call. */
    *(.iram1 .iram1.* .phyiram .phyiram.*)
    . = ALIGN(4);
    _iram_end = .;
  } > iram

  .data : ALIGN(4)
  {
    *(.data .data.* .sdata .sdata.*)
    /* Constants that those handlers read. */
    *(.dram1 .dram1.*)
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

  /* Never cleared: what a program leaves for the next start. */
  .rtc_slow (NOLOAD) : ALIGN(4)
  {
    *(.rtc_slow.auris)
    *(.rtc_slow.clock)
    *(.rtc_slow.sleep)
    _kept_start = .;
    *(.rtc_slow.kept.*)
    _kept_end = .;
    *(.rtc_slow .rtc_slow.*)
  } > rtc_slow

  /* At a fixed address, also if a constant wants a larger alignment. That one then gets it inside.
     Otherwise all constants would move away from the headers, and the filler would be back. */
  .rodata (ORIGIN(constants)) :
  {
    /* There only if a thread sends the log. Then a panic sends the rest of it. */
    _log_mark_start = .;
    *(.rodata.auris_log_mark)
    _log_mark_end = .;
    *(.rodata .rodata.* .srodata .srodata.*)
    . = ALIGN(4);
    /* espflash makes a part in flash longer if it would end this close behind the start of a
       page. Then the code would no longer follow directly. Here, `.` counts from the start of the
       constants, which is 0x20 into a page. */
    . += ((. + 0x20) % 64K < 0x24) ? 0x24 - (. + 0x20) % 64K : 0;
    _constants_end = .;
  } > constants

  /* The code follows the constants in the program file, 8 bytes later, because each part has a
     header there. Flash is mapped in pages of 64 KiB, so an address and its place in flash have
     to agree in the last 16 bits. The page where the constants end is then mapped twice: for the
     constants and for the code. Without that, there would be up to 64 KiB of filler in between.
     Each function keeps its literals close by, because an instruction reaches only 256 KiB. */
  .text (ORIGIN(code) + (_constants_end + 8) % 64K) :
  {
    *(.literal .text .literal.* .text.*)
    . = ALIGN(4);
  } > code

  /* The texts of log messages. They stay in this file and go to no device. The place of a text in here is
     its number, and a program without messages has no such part. */
  .auris_log 0 (INFO) : { *(.auris_log) }

  /* Refused below. */
  .tdata : { *(.tdata .tdata.*) } > constants
  .tbss (NOLOAD) : { *(.tbss .tbss.*) } > constants
  .init_array : { KEEP(*(.preinit_array .init_array .init_array.* .ctors .ctors.*)) } > constants

  /DISCARD/ : { *(.eh_frame .eh_frame.* .eh_frame_hdr .gcc_except_table .gcc_except_table.*) }
}

ASSERT(SIZEOF(.tdata) + SIZEOF(.tbss) == 0, "a variable for each thread, such as _Thread_local in C, does not work in Auris");
ASSERT(SIZEOF(.init_array) == 0, "a function that runs before main, such as a constructor in C, does not work in Auris");
ASSERT(SIZEOF(.auris_log) <= 64K, "the texts of all log messages together are longer than 64 KiB, with the names of their files");

/* The stack takes what is left of the main data RAM and grows down from its end. */
_stack_top = ORIGIN(main_data) + LENGTH(main_data);
_stack_least = 8K;
ASSERT(_stack_top - _bss_end >= _stack_least, "less than 8 KiB of the main data RAM is left for the stack");

/* The rest is free for later versions of Auris. */
_kept_size = _kept_end - _kept_start;
ASSERT(_kept_size <= 4096, "more than 4096 bytes for data that is kept in sleep");

/* Only for `auris build`, which reports how much of each region is in use. */
_region_main_data = ORIGIN(main_data);
_region_main_data_size = LENGTH(main_data);
_region_upper = ORIGIN(upper);
_region_upper_size = LENGTH(upper);
_region_iram = ORIGIN(iram);
_region_iram_size = LENGTH(iram);
_region_rtc_slow = ORIGIN(rtc_slow);
_region_rtc_slow_size = LENGTH(rtc_slow);

/* Exceptions are reported on the 11 KiB stack that the ROM and the bootloader used. It is
   idle by now, and it still works when the program has ruined its own. */
_fault_stack_top = 0x3FFE3F20;

/* The ROM's copies. In instruction RAM, which only accepts whole words, they work only with an
   aligned destination and a length that is a multiple of 4. */
memcmp = 0x4000c260;
memcpy = 0x4000c2c8;
memmove = 0x4000c3c0;
memset = 0x4000c44c;
