// mars-pinch: the shared-memory file the shell reads each frame of a pinch, and the gesture's state written into it.
#include "state.hpp"

#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

#include <new>
#include <stdexcept>

namespace mars_pinch {

    namespace {

        pinch::SShared* g_shared = nullptr;

    }

    void openState() {
        const std::string PATH = pinch::statePath();
        const int         FD   = open(PATH.c_str(), O_RDWR | O_CREAT | O_CLOEXEC, 0600);
        if (FD < 0)
            throw std::runtime_error("[mars-pinch] can't open " + PATH);

        struct stat st{};
        const bool  FRESH = fstat(FD, &st) != 0 || st.st_size < sc<off_t>(pinch::STATE_BYTES);
        if (FRESH && ftruncate(FD, pinch::STATE_BYTES) != 0) {
            close(FD);
            throw std::runtime_error("[mars-pinch] can't size " + PATH);
        }

        void* mapped = mmap(nullptr, pinch::STATE_BYTES, PROT_READ | PROT_WRITE, MAP_SHARED, FD, 0);
        close(FD);
        if (mapped == MAP_FAILED)
            throw std::runtime_error("[mars-pinch] can't map " + PATH);

        if (FRESH)
            g_shared = new (mapped) pinch::SShared{};
        else
            g_shared = std::launder(sc<pinch::SShared*>(mapped));

        if (const uint32_t SEQ = g_shared->seq.load(std::memory_order_relaxed); SEQ & 1)
            g_shared->seq.store(SEQ + 1, std::memory_order_release);

        pinch::SData before;
        g_data        = {};
        g_data.serial = pinch::read(*g_shared, before) ? before.serial : 0;
        publish();
    }

    void closeState() {
        if (!g_shared)
            return;
        munmap(g_shared, pinch::STATE_BYTES);
        g_shared = nullptr;
    }

    void publish() {
        if (g_shared)
            pinch::publish(*g_shared, g_data);
    }

}
