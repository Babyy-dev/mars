#pragma once

#include <QtGlobal>
#include <array>
#include <memory>
#include <unistd.h>

struct DmabufPlanes {
    quint32 width = 0;
    quint32 height = 0;
    quint32 fourcc = 0;
    quint64 modifier = 0;
    int count = 0;
    std::array<int, 4> fds{-1, -1, -1, -1};
    std::array<quint32, 4> strides{};
    std::array<quint32, 4> offsets{};

    DmabufPlanes() = default;
    DmabufPlanes(const DmabufPlanes &) = delete;
    DmabufPlanes &operator=(const DmabufPlanes &) = delete;
    ~DmabufPlanes()
    {
        for (const int fd : fds)
            if (fd >= 0)
                ::close(fd);
    }
};

using SharedPlanes = std::shared_ptr<const DmabufPlanes>;
