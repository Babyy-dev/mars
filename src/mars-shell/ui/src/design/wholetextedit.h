#pragma once

#include <QtQml/qqmlregistration.h>
#include <QtQuick/private/qquicktextedit_p.h>

class WholeTextEdit : public QQuickTextEdit
{
    Q_OBJECT
    QML_ELEMENT
public:
    explicit WholeTextEdit(QQuickItem *parent = nullptr);

protected:
    void updatePolish() override;
};
