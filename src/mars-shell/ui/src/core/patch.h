#pragma once

#include <QVariant>

namespace patch {

void merge(QVariant &target, const QVariant &patch);

}
