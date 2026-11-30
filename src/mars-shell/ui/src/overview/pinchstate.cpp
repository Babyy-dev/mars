#include "pinchstate.h"

#include <cstring>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

namespace pinch = mars_hypr::pinch;

namespace {

static_assert(int(PinchState::SpreadReopen) == int(pinch::ePhase::SPREAD_REOPEN));
static_assert(int(PinchState::SpreadHeld) == int(pinch::ePhase::SPREAD_HELD));
static_assert(int(PinchState::Open) == int(pinch::ePhase::OPEN));

bool fingersDown(pinch::ePhase phase)
{
    return phase == pinch::ePhase::HELD || phase == pinch::ePhase::SPREAD_HELD;
}

}

PinchState::~PinchState() { unmap(); }

void PinchState::unmap()
{
    if (m_shared)
        munmap(const_cast<pinch::SShared *>(m_shared), pinch::STATE_BYTES);
    m_shared = nullptr;
}

void PinchState::attach()
{
    const std::string path = pinch::statePath();
    struct stat file{};
    const bool sameFile = m_shared && stat(path.c_str(), &file) == 0 && file.st_dev == m_device
                          && file.st_ino == m_inode;
    if (sameFile)
        return;
    unmap();
    const int fd = open(path.c_str(), O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return;
    if (fstat(fd, &file) == 0 && file.st_size >= off_t(pinch::STATE_BYTES)) {
        void *mapped = mmap(nullptr, pinch::STATE_BYTES, PROT_READ, MAP_SHARED, fd, 0);
        if (mapped != MAP_FAILED) {
            m_shared = static_cast<const pinch::SShared *>(mapped);
            m_device = file.st_dev;
            m_inode = file.st_ino;
        }
    }
    close(fd);
}

PinchState::Reading PinchState::refresh(int serial)
{
    if (!m_shared)
        return Replaced;
    pinch::SData latest;
    if (!pinch::read(*m_shared, latest))
        return Waiting;
    const uint32_t wanted = uint32_t(serial);
    if (latest.serial != wanted)
        return latest.serial < wanted ? Waiting : Replaced;
    const int64_t now = pinch::nowNs();
    const double z = pinch::zoomAt(latest, now);
    const double grip = pinch::gripAt(latest, now);
    const bool landed = !fingersDown(latest.phase) && pinch::settled(latest, now);
    const bool moved = std::memcmp(&latest, &m_data, sizeof latest) != 0 || z != m_z
                       || grip != m_grip || landed != m_settled;
    m_data = latest;
    m_z = z;
    m_grip = grip;
    m_settled = landed;
    if (moved)
        Q_EMIT changed();
    return Current;
}

QPointF PinchState::offset(QRectF slot, QSizeF screen, double z, double grip) const
{
    const mars_hypr::SRect slotRect{slot.x(), slot.y(), slot.width(), slot.height()};
    const mars_hypr::SVec held =
        pinch::holdOffset(z, pinch::fadeAt(m_data, z), m_data.from, m_data.at,
                          slotRect, screen.width(), screen.height(), grip);
    return {held.x, held.y};
}
