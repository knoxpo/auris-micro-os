/* The memory of the ESP32, as a program that the Auris bootloader starts uses it. */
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
  /* Keeps its content through a reset, but not without power. */
  rtc_slow  (RW) : ORIGIN = 0x50000000, LENGTH = 8K
  /* The program file has 32 bytes of headers in front of the constants, and flash is mapped in
     whole pages, so they start 32 bytes into a page. auris-sections.x says where code starts. */
  constants (R)  : ORIGIN = 0x3F400020, LENGTH = 4M - 0x20
  code      (RX) : ORIGIN = 0x400D0000, LENGTH = 3264K
}
