/* Lets SQLite use the files of the Vita.
 *
 * SQLite has code for the files of Unix, and lets others replace the system calls in it. The Vita
 * has most of these calls. This file replaces those that are missing or work differently. */

#include <errno.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdbool.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include "sqlite3.h"

#define MAX_OPEN_FILES 1024

/* SQLite compares the numbers of two files to see whether they are the same file. The Vita does not
 * number its files, so the number is made from the path. This is the hash function FNV-1a. */
static unsigned file_number(const char *path) {
  unsigned hash = 2166136261u;
  char previous = 0;

  for (; *path; path++) {
    char character = *path;

    /* "ux0:data" and "ux0:/data" are the same. */
    bool is_extra_slash = character == '/' && (previous == '/' || previous == ':');
    if (is_extra_slash) continue;

    /* So are "ux0:data" and "ux0:DATA". */
    if (character >= 'A' && character <= 'Z') character += 'a' - 'A';

    hash = (hash ^ (unsigned char)character) * 16777619u;
    previous = character;
  }

  return hash;
}

/* The numbers of the open files. */
static unsigned open_file_numbers[MAX_OPEN_FILES];

/* Each of the two fields only holds 16 bits. */
static void set_file_number(struct stat *status, unsigned number) {
  status->st_ino = number;
  status->st_dev = number >> 16;

  /* With 0, SQLite would warn that the file was deleted. */
  status->st_nlink = 1;
}

static int vita_open(const char *path, int flags, int mode) {
  int file = open(path, flags, mode);
  if (file >= MAX_OPEN_FILES) {
    close(file);
    errno = EMFILE;
    return -1;
  }

  if (file >= 0) open_file_numbers[file] = file_number(path);

  return file;
}

static int vita_fstat(int file, struct stat *status) {
  int result = fstat(file, status);
  if (result == 0) set_file_number(status, open_file_numbers[file]);

  return result;
}

static int vita_stat(const char *path, struct stat *status) {
  int result = stat(path, status);
  if (result == 0) set_file_number(status, file_number(path));

  return result;
}

/* The Vita cannot lock files, so every lock succeeds. They would only keep other apps away: between
 * the connections of one app, SQLite keeps the locks in memory. */
static int vita_fcntl(int file, int command, ...) {
  va_list arguments;
  va_start(arguments, command);
  int result = 0;

  if (command == F_GETLK) {
    va_arg(arguments, struct flock *)->l_type = F_UNLCK;
  } else if (command != F_SETLK && command != F_SETLKW) {
    result = fcntl(file, command, va_arg(arguments, int));
  }

  va_end(arguments);

  return result;
}

/* Called by SQLite instead of fchown, see compile.sh. Files on the Vita have no owner. */
int vita_fchown(int file, uid_t user, gid_t group) { return 0; }

/* Paths on the Vita start with a drive, as in "ux0:data". Those without one are in the app. */
static int vita_full_path(sqlite3_vfs *vfs, const char *path, int size, char *full_path) {
  const char *colon = strchr(path, ':');
  const char *slash = strchr(path, '/');
  bool has_drive = colon && (!slash || colon < slash);

  const char *start = has_drive ? "" : path[0] == '/' ? "app0:" : "app0:/";
  if (strlen(start) + strlen(path) >= (size_t)size) return SQLITE_CANTOPEN;

  strcpy(full_path, start);
  strcat(full_path, path);

  return SQLITE_OK;
}

/* Unix reads random numbers from a file, which the Vita does not have. */
static int vita_randomness(sqlite3_vfs *vfs, int size, char *bytes) {
  const int max_size_of_call = 256;

  for (int done = 0; done < size; done += max_size_of_call) {
    int left = size - done;
    int part = left < max_size_of_call ? left : max_size_of_call;
    if (getentropy(bytes + done, part) != 0) return done;
  }

  return size;
}

/* SQLite calls this once when it starts, before any other thread can use it, see compile.sh. */
int vita_start(const char *unused) {
  /* Of the variants for Unix, this one keeps in memory what the connections of a WAL database
   * share. The others need a file for it that is mapped into memory. */
  sqlite3_vfs *vfs = sqlite3_vfs_find("unix-excl");
  if (!vfs) return SQLITE_ERROR;

  vfs->xSetSystemCall(vfs, "open", (sqlite3_syscall_ptr)vita_open);
  vfs->xSetSystemCall(vfs, "fstat", (sqlite3_syscall_ptr)vita_fstat);
  vfs->xSetSystemCall(vfs, "stat", (sqlite3_syscall_ptr)vita_stat);
  vfs->xSetSystemCall(vfs, "fcntl", (sqlite3_syscall_ptr)vita_fcntl);
  vfs->xFullPathname = vita_full_path;
  vfs->xRandomness = vita_randomness;

  bool is_default = true;

  return sqlite3_vfs_register(vfs, is_default);
}
