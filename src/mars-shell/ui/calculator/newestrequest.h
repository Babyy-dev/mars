#pragma once

#include <QtGlobal>
#include <mutex>

#include "requestkind.h"

class Calculator;

class NewestRequest
{
public:
    void arrived(RequestKind kind, quint64 serial);
    void cancel(quint64 serial);
    void stopAll();
    bool startIfCurrent(Calculator &calculator, RequestKind kind, quint64 serial);
    void finish(Calculator &calculator);

private:
    void abortRunning();

    std::mutex m_mutex;
    quint64 m_newest = 0;
    quint64 m_newestCommit = 0;
    Calculator *m_running = nullptr;
    RequestKind m_runningKind = RequestKind::Live;
};
