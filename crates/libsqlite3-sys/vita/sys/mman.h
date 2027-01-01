/* The Vita cannot map files into memory, so VitaSDK has no such header.
 *
 * SQLite only maps the file that the connections of a WAL database share, and only when the first
 * connection is read-only. All connections are in the same app, so plain memory does as well.
 * SQLite expects it to be zero at first. */
#pragma once

#include <stdlib.h>
#include <sys/types.h>

#define PROT_READ 1
#define PROT_WRITE 2
#define MAP_SHARED 1
#define MAP_FAILED ((void *)-1)

static inline void *mmap(void *address, size_t size, int protection, int flags, int file,
                         off_t offset) {
  void *memory = calloc(1, size);

  return memory ? memory : MAP_FAILED;
}

static inline int munmap(void *memory, size_t size) {
  free(memory);

  return 0;
}
