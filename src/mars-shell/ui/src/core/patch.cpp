#include "patch.h"

#include <QVariantMap>

namespace patch {

void merge(QVariant &target, const QVariant &patch)
{
    if (patch.typeId() != QMetaType::QVariantMap) {
        target = patch;
        return;
    }
    QVariantMap merged = target.typeId() == QMetaType::QVariantMap ? target.toMap() : QVariantMap();
    const QVariantMap changes = patch.toMap();
    for (auto it = changes.begin(); it != changes.end(); ++it) {
        const bool jsonNull = it.value().isNull();
        if (jsonNull) {
            merged.remove(it.key());
            continue;
        }
        QVariant child = merged.value(it.key());
        merge(child, it.value());
        merged.insert(it.key(), child);
    }
    target = merged;
}

}
