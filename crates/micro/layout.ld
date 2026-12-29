/* Three parts, each one page further, so that the file needs no filling between them. Tables for unwinding are never used. */
SECTIONS {
  . = 0x200000;
  .rodata : { *(.rodata .rodata.*) }
  . = . + 0x1000;
  .text : { *(.text .text.*) }
  . = . + 0x1000;
  .data : { *(.data .data.* .data.rel.ro .data.rel.ro.* .got .got.*) }
  .bss : { *(.bss .bss.*) }
  /DISCARD/ : { *(.eh_frame .eh_frame_hdr .gcc_except_table .gcc_except_table.* .comment .note.*) }
}
