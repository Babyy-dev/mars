#include "pipewriter.h"

#include <cerrno>
#include <fcntl.h>
#include <poll.h>
#include <unistd.h>

PipeWriter::PipeWriter(int fd, int stop, std::chrono::steady_clock::time_point deadline)
    : m_fd(fd), m_stop(stop), m_deadline(deadline)
{
    ::fcntl(m_fd, F_SETFL, ::fcntl(m_fd, F_GETFL) | O_NONBLOCK);
    open(QIODevice::WriteOnly | QIODevice::Unbuffered);
}

PipeWriter::~PipeWriter()
{
    close();
    ::close(m_fd);
}

qint64 PipeWriter::readData(char *, qint64)
{
    return -1;
}

qint64 PipeWriter::writeData(const char *bytes, qint64 size)
{
    qint64 written = 0;
    while (written < size) {
        const ssize_t step = ::write(m_fd, bytes + written, size - written);
        if (step > 0)
            written += step;
        else if (step < 0 && errno == EINTR)
            continue;
        else if (step < 0 && errno == EAGAIN && waitUntilWritable())
            continue;
        else
            return -1;
    }
    return written;
}

bool PipeWriter::waitUntilWritable() const
{
    using namespace std::chrono;
    const auto left = ceil<milliseconds>(m_deadline - steady_clock::now());
    if (left <= milliseconds::zero())
        return false;
    pollfd waited[]{{m_fd, POLLOUT, 0}, {m_stop, POLLIN, 0}};
    const int ready = ::poll(waited, 2, int(left.count()));
    return ready > 0 && waited[1].revents == 0 && (waited[0].revents & POLLOUT);
}
