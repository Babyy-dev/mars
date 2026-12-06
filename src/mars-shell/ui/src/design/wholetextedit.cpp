#include "wholetextedit.h"

WholeTextEdit::WholeTextEdit(QQuickItem *parent)
    : QQuickTextEdit(parent)
{
    connect(this, &QQuickTextEdit::textChanged, this, &QQuickItem::polish);
    connect(this, &QQuickTextEdit::textFormatChanged, this, &QQuickItem::polish);
}

void WholeTextEdit::updatePolish()
{
    if (textFormat() != PlainText)
        setFlag(ItemObservesViewport, false);
    QQuickTextEdit::updatePolish();
}
