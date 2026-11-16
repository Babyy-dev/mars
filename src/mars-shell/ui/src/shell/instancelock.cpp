#include "instancelock.h"

#include <QDir>
#include <cstdio>
#include <fcntl.h>
#include <sys/file.h>
#include <unistd.h>

bool holdInstanceLock(const QString &dir, const QString &fileName)
{
    QDir().mkpath(dir);
    const QByteArray path = (dir + u'/' + fileName).toLocal8Bit();
    const int fd = ::open(path.constData(), O_RDWR | O_CREAT | O_CLOEXEC, 0600);
    if (fd < 0)
        return true;
    if (::flock(fd, LOCK_EX | LOCK_NB) != 0) {
        char holder[32] = {};
        (void)!::read(fd, holder, sizeof holder - 1);
        std::fprintf(stderr, "mars-ui: another one runs (pid %s)\n", holder);
        ::close(fd);
        return false;
    }
    (void)!::ftruncate(fd, 0);
    const QByteArray pid = QByteArray::number(::getpid()) + '\n';
    (void)!::write(fd, pid.constData(), size_t(pid.size()));
    return true;
}
