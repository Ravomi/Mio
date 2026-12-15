ENTRY(_start)

/* Models an ESP32-C3 / CH32V-class MCU: code + const data (.text/.rodata, incl. CJK fonts)
 * live in a FLASH budget, mutable state + stack in a 128 KB SRAM budget. Under
 * `qemu-system-riscv32 -machine virt -bios none -kernel` both regions are plain DRAM and
 * the ELF loader places every section directly, so no .data copy-down is required. */
MEMORY
{
  FLASH (rx) : ORIGIN = 0x80000000, LENGTH = 1M
  RAM (rwx)  : ORIGIN = 0x80100000, LENGTH = 128K
}

_estack = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS
{
  .text ORIGIN(FLASH) :
  {
    KEEP(*(.text.init))
    *(.text .text.*)
  } > FLASH

  .rodata : ALIGN(4)
  {
    *(.srodata .srodata.* .rodata .rodata.*)
  } > FLASH

  .data : ALIGN(4)
  {
    *(.data .data.* .sdata .sdata.*)
  } > RAM

  .bss (NOLOAD) : ALIGN(4)
  {
    _sbss = .;
    *(.bss .bss.* .sbss .sbss.* COMMON)
    . = ALIGN(4);
    _ebss = .;
  } > RAM

  /DISCARD/ :
  {
    *(.eh_frame)
  }
}
