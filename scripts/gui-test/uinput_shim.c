/* Test only. Preloaded into the app under test so that its "virtual keyboard" never reaches the
 * real seat: opening /dev/uinput gives a socket to the test harness instead, and every
 * input_event the app writes goes to the nested GNOME Shell of the test. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/uinput.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static int shim_fd = -1;

static int connect_harness(void) {
    const char *path = getenv("W11C_TEST_UINPUT_SOCKET");
    struct sockaddr_un addr = {.sun_family = AF_UNIX};
    if (!path || strlen(path) >= sizeof(addr.sun_path)) { errno = ENOENT; return -1; }
    strcpy(addr.sun_path, path);
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return -1;
    if (connect(fd, (struct sockaddr *)&addr, sizeof addr) < 0) { close(fd); return -1; }
    return shim_fd = fd;
}

#define OPEN_BODY(NAME)                                                        \
    if (path && strcmp(path, "/dev/uinput") == 0) return connect_harness();    \
    mode_t mode = 0;                                                           \
    if (flags & (O_CREAT | O_TMPFILE)) { va_list ap; va_start(ap, flags); mode = va_arg(ap, mode_t); va_end(ap); } \
    static int (*real)(const char *, int, ...);                                \
    if (!real) real = dlsym(RTLD_NEXT, NAME);                                  \
    return real(path, flags, mode);

int open(const char *path, int flags, ...) { OPEN_BODY("open") }
int open64(const char *path, int flags, ...) { OPEN_BODY("open64") }

/* The app waits for its device to show up in /sys/class/input with an event node in /dev/input.
 * run.sh binds a writable folder over /sys/class/input and a file at /dev/input/event99; on
 * UI_DEV_SETUP the device name is written there, so that wait succeeds like on a real seat. */
static void publish_name(const void *setup) {
    const char *name = (const char *)setup + 8; /* struct uinput_setup: input_id (8 bytes), name[80] */
    static int (*real)(const char *, int, ...);
    if (!real) real = dlsym(RTLD_NEXT, "open");
    int fd = real("/sys/class/input/input99/name", O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0644);
    if (fd < 0) return;
    size_t len = strnlen(name, 80);
    if (write(fd, name, len) < 0 || write(fd, "\n", 1) < 0) { /* best effort */ }
    close(fd);
}

int ioctl(int fd, unsigned long request, ...) {
    va_list ap; va_start(ap, request); void *arg = va_arg(ap, void *); va_end(ap);
    /* Only uinput's own requests: once the app has closed its "keyboard", the number is reused,
     * and swallowing everything left a later socket in blocking mode. */
    if (fd >= 0 && fd == shim_fd && _IOC_TYPE(request) == UINPUT_IOCTL_BASE) {
        if (request == 0x405c5503UL /* UI_DEV_SETUP */ && arg) publish_name(arg);
        return 0;
    }
    static int (*real)(int, unsigned long, ...);
    if (!real) real = dlsym(RTLD_NEXT, "ioctl");
    return real(fd, request, arg);
}
