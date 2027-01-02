/* Rust's standard library needs readlink, which the Vita's C library lacks. The Vita
   has no symbolic links, so fork, which always fails, stands in for it. */
PROVIDE(readlink = fork);

/* Free space after the code. The Vita's loader needs a description of the program,
   which can only be written there once the program is linked. So can the version of the app. */
SECTIONS
{
  .vita_module_info : ALIGN(16)
  {
    BYTE(0);
    . += 0x3fff;
  }
  .vitakit_version :
  {
    vitakit_app_version = .;
    BYTE(0);
    . += 0x7f;
  }
}
INSERT AFTER .fini;
