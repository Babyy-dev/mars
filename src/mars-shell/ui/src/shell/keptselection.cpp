#include "keptselection.h"

#include <QCoreApplication>

KeptSelection::KeptSelection(KeptFiles files, QObject *parent)
    : QObject(parent)
    , m_types(files.types)
    , m_kept(std::make_unique<KeptClipboard>(std::move(files), [this] {
        QMetaObject::invokeMethod(this, &KeptSelection::ended, Qt::QueuedConnection);
    }))
{
    connect(qApp, &QCoreApplication::aboutToQuit, this, &KeptSelection::stop);
}

KeptSelection::~KeptSelection() = default;

bool KeptSelection::holds(const QVariantMap &types) const
{
    for (auto type = m_types.cbegin(); type != m_types.cend(); ++type)
        if (types.value(type.key()) != type.value())
            return false;
    return true;
}

void KeptSelection::stop()
{
    m_kept.reset();
}
