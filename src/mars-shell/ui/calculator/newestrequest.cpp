#include "newestrequest.h"

#include <libqalculate/qalculate.h>
#include <limits>

void NewestRequest::arrived(RequestKind kind, quint64 serial)
{
    const std::lock_guard lock(m_mutex);
    m_newest = serial;
    if (kind == RequestKind::Commit)
        m_newestCommit = serial;
    if (kind == RequestKind::Commit || m_runningKind == RequestKind::Live)
        abortRunning();
}

void NewestRequest::cancel(quint64 serial)
{
    const std::lock_guard lock(m_mutex);
    m_newest = serial;
    m_newestCommit = serial;
    abortRunning();
}

void NewestRequest::stopAll()
{
    cancel(std::numeric_limits<quint64>::max());
}

bool NewestRequest::startIfCurrent(Calculator &calculator, RequestKind kind, quint64 serial)
{
    const std::lock_guard lock(m_mutex);
    const quint64 current = kind == RequestKind::Commit ? m_newestCommit : m_newest;
    if (serial != current)
        return false;
    calculator.startControl();
    m_running = &calculator;
    m_runningKind = kind;
    return true;
}

void NewestRequest::finish(Calculator &calculator)
{
    const std::lock_guard lock(m_mutex);
    calculator.stopControl();
    m_running = nullptr;
}

void NewestRequest::abortRunning()
{
    if (m_running)
        m_running->abort();
}
