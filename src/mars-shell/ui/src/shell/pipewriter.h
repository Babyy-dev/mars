#pragma once

#include <QIODevice>
#include <chrono>

class PipeWriter : public QIODevice
{
public:
    PipeWriter(int fd, int stop, std::chrono::steady_clock::time_point deadline);
    ~PipeWriter() override;

    bool isSequential() const override { return true; }
    std::chrono::steady_clock::time_point deadline() const { return m_deadline; }

protected:
    qint64 readData(char *into, qint64 size) override;
    qint64 writeData(const char *bytes, qint64 size) override;

private:
    bool waitUntilWritable() const;

    const int m_fd;
    const int m_stop;
    const std::chrono::steady_clock::time_point m_deadline;
};
