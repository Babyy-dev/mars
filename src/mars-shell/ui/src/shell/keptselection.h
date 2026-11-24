#pragma once

#include <QObject>
#include <QVariantMap>
#include <memory>

#include "keptclipboard.h"

class KeptSelection : public QObject
{
    Q_OBJECT
public:
    KeptSelection(KeptFiles files, QObject *parent);
    ~KeptSelection() override;

    bool holds(const QVariantMap &types) const;

Q_SIGNALS:
    void ended();

private:
    void stop();

    const QVariantMap m_types;
    std::unique_ptr<KeptClipboard> m_kept;
};
