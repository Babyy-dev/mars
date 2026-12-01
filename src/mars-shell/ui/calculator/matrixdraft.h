#pragma once

#include <QList>
#include <QObject>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

class MatrixDraft : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(int rows READ rows NOTIFY shapeChanged FINAL)
    Q_PROPERTY(int columns READ columns NOTIFY shapeChanged FINAL)
    Q_PROPERTY(QStringList cells READ cells NOTIFY cellsChanged FINAL)
    Q_PROPERTY(int cursor READ cursor NOTIFY cursorChanged FINAL)
    Q_PROPERTY(QString expression READ expression NOTIFY cellsChanged FINAL)
public:
    static constexpr int kLargestSide = 6;

    using QObject::QObject;

    int rows() const { return int(m_grid.size()); }
    int columns() const { return int(m_grid.front().size()); }
    QStringList cells() const;
    int cursor() const { return m_row * columns() + m_column; }
    int row() const { return m_row; }
    int column() const { return m_column; }
    QString expression() const;

    Q_INVOKABLE void clear();
    Q_INVOKABLE void reset(int rowCount, int columnCount, const QStringList &values);
    Q_INVOKABLE void write(int index, const QString &text);
    Q_INVOKABLE void place(int index);
    Q_INVOKABLE void tab();
    Q_INVOKABLE void backtab();
    Q_INVOKABLE void enter();
    Q_INVOKABLE void move(int rowStep, int columnStep);
    Q_INVOKABLE bool typed(int key, int modifiers, bool caretAtStart, bool caretAtEnd);

Q_SIGNALS:
    void shapeChanged();
    void cellsChanged();
    void cursorChanged();
    void finished();

private:
    void setCursor(int row, int column);
    void addRow();
    void addColumn();
    bool rowIsEmpty(int row) const;
    int filledRows() const;
    int filledColumns() const;

    QList<QStringList> m_grid{QStringList{QString()}};
    int m_row = 0;
    int m_column = 0;
};
