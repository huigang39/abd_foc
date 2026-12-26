#include "board_protection.h"
#include <errno.h>
#include <stddef.h>
#include <sys/stat.h>

void *_sbrk(ptrdiff_t increment) {
    extern char __heap_start__[], __heap_end__[];
    static char *cursor;
    if (!cursor)
        cursor = __heap_start__;
    if (increment < 0 || (size_t)increment > (size_t)(__heap_end__ - cursor)) {
        errno = ENOMEM;
        return (void *)-1;
    }
    char *previous = cursor;
    cursor += increment;
    return previous;
}

int _close(int fd) {
    (void)fd;
    errno = EBADF;
    return -1;
}

int _fstat(int fd, struct stat *s) {
    (void)fd;
    (void)s;
    errno = ENOSYS;
    return -1;
}

int _isatty(int fd) {
    (void)fd;
    return 0;
}

int _lseek(int fd, int offset, int whence) {
    (void)fd;
    (void)offset;
    (void)whence;
    errno = ENOSYS;
    return -1;
}

int _read(int fd, void *data, size_t size) {
    (void)fd;
    (void)data;
    (void)size;
    errno = ENOSYS;
    return -1;
}

int _write(int fd, const void *data, size_t size) {
    (void)fd;
    (void)data;
    (void)size;
    errno = ENOSYS;
    return -1;
}

int _getpid(void) {
    return 1;
}

int _kill(int pid, int sig) {
    (void)pid;
    (void)sig;
    errno = ESRCH;
    return -1;
}

void _exit(int status) {
    (void)status;
    board_emergency_stop();
    for (;;) {
    }
}
