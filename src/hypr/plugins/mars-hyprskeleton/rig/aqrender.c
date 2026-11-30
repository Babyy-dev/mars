#include <fcntl.h>
static int fd = -1;
static int node(void) {
    if (fd < 0)
        fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    return fd;
}
int _ZN10Aquamarine16CHeadlessBackend5drmFDEv(void* self) { (void)self; return node(); }
int _ZN10Aquamarine16CHeadlessBackend15drmRenderNodeFDEv(void* self) { (void)self; return node(); }
