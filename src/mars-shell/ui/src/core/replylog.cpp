#include "replylog.h"

#include <cstdio>

using namespace Qt::StringLiterals;

void ReplyLog::report(bool ok, const QVariantMap &error) const
{
    if (ok)
        return;
    std::fprintf(stderr, "mars-ui: %s: %s %s\n", qPrintable(m_what),
                 qPrintable(error.value(u"code"_s).toString()),
                 qPrintable(error.value(u"msg"_s).toString()));
}
