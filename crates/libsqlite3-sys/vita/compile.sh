#!/bin/sh
# Compiles SQLite for the Vita into libsqlite3.a, which is committed. This is only needed after a
# change of SQLite, files.c or this file, and needs VitaSDK: VITASDK=<directory> vita/compile.sh
set -e
cd "$(dirname "$0")"

objects=$(mktemp -d)

# The options that the build.rs of libsqlite3-sys sets too. Left out, to save space, are full-text
# search, R*Trees, the table dbstat and soundex().
usual_options="
  -DSQLITE_CORE
  -DSQLITE_DEFAULT_FOREIGN_KEYS=1
  -DSQLITE_ENABLE_API_ARMOR
  -DSQLITE_ENABLE_COLUMN_METADATA
  -DSQLITE_ENABLE_STAT4
  -DSQLITE_THREADSAFE=1
  -DSQLITE_USE_URI
  -DHAVE_ISNAN
  -DHAVE_LOCALTIME_R
  -DHAVE_USLEEP=1
  -DNDEBUG
"

# The Vita has pread and pwrite. It has no file locks, and cannot map files, load libraries or open
# directories. It has no directory for temporary files either, so they stay in memory.
vita_options="
  -DSQLITE_OS_UNIX=1
  -DHAVE_PREAD
  -DHAVE_PWRITE
  -DSQLITE_ENABLE_LOCKING_STYLE=0
  -DSQLITE_MAX_MMAP_SIZE=0
  -DSQLITE_OMIT_LOAD_EXTENSION
  -DSQLITE_DISABLE_DIRSYNC
  -DSQLITE_TEMP_STORE=3
  -DSQLITE_STMTJRNL_SPILL=-1
"

# The functions in files.c that SQLite calls by name.
file_options="
  -DSQLITE_EXTRA_INIT_MUTEXED=vita_start
  -Dfchown=vita_fchown
"

# Rust expects enums of full size. The sections let an app leave out the functions it does not use.
compiler_options="-O2 -mthumb -fno-pic -fno-short-enums -ffunction-sections -fdata-sections"

for source in ../sqlite3/sqlite3.c files.c; do
  "$VITASDK/bin/arm-vita-eabi-gcc" $compiler_options $usual_options $vita_options $file_options \
    -I . -I ../sqlite3 -c "$source" -o "$objects/$(basename "$source" .c).o" &
  compilers="$compilers $!"
done
for compiler in $compilers; do wait "$compiler"; done

# D leaves out the time and the user, so the same source always gives the same file.
rm -f libsqlite3.a
"$VITASDK/bin/arm-vita-eabi-ar" rcsD libsqlite3.a "$objects/sqlite3.o" "$objects/files.o"
rm -r "$objects"
