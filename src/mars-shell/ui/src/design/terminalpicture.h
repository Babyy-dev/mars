#pragma once

#include <QFont>
#include <QQuickItem>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>
#include <vector>

class QRawFont;
class QSGNode;

class TerminalPicture : public QQuickItem
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QVariantList lines READ lines WRITE setLines NOTIFY linesChanged)
    Q_PROPERTY(int rows READ rows WRITE setRows NOTIFY rowsChanged)
    Q_PROPERTY(int columns READ columns WRITE setColumns NOTIFY columnsChanged)
    Q_PROPERTY(QString codeFont READ codeFont WRITE setCodeFont NOTIFY codeFontChanged)
    Q_PROPERTY(QString emojiFont READ emojiFont WRITE setEmojiFont NOTIFY emojiFontChanged)
    Q_PROPERTY(double inset READ inset WRITE setInset NOTIFY insetChanged)
    Q_PROPERTY(double pixelSize READ pixelSize WRITE setPixelSize NOTIFY pixelSizeChanged)
public:
    explicit TerminalPicture(QQuickItem *parent = nullptr);

    QVariantList lines() const { return m_lines; }
    void setLines(const QVariantList &lines);
    int rows() const { return m_shownRows; }
    void setRows(int rows);
    int columns() const { return m_columns; }
    void setColumns(int columns);
    QString codeFont() const { return m_codeFont; }
    void setCodeFont(const QString &family);
    QString emojiFont() const { return m_emojiFont; }
    void setEmojiFont(const QString &family);
    double inset() const { return m_inset; }
    void setInset(double inset);
    double pixelSize() const { return m_pixelSize; }
    void setPixelSize(double pixels);

Q_SIGNALS:
    void linesChanged();
    void rowsChanged();
    void columnsChanged();
    void codeFontChanged();
    void emojiFontChanged();
    void insetChanged();
    void pixelSizeChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *oldNode, UpdatePaintNodeData *data) override;
    void geometryChange(const QRectF &newGeometry, const QRectF &oldGeometry) override;

private:
    enum class Drawn { AsRun, CellByCell };

    struct Run
    {
        QString text;
        int column = 0;
        int cellWidth = 1;
        int cells = 0;
        QString ink;
        QString ground;
        QFont font;
        bool cursor = false;
        Drawn drawn = Drawn::AsRun;
    };

    struct Row
    {
        std::vector<Run> runs;
        int rightFrom = -1;
        int gap = 0;
    };

    void layOut();
    Row rowFrom(const QVariantList &line, const QRawFont &code) const;
    int rightShift(const Row &row) const;
    void fitHeight();
    QFont cellFont(const QString &family) const;
    Run runFrom(const QVariantList &recorded, int column, const QRawFont &code) const;
    void addRun(QSGNode *root, const Run &run, int row, int shift) const;
    void addText(QSGNode *root, const QString &text, const QFont &font, const QColor &ink,
                 QPointF baselineStart) const;

    QVariantList m_lines;
    int m_shownRows = 0;
    int m_columns = 0;
    QString m_codeFont;
    QString m_emojiFont;
    double m_inset = 0;
    double m_pixelSize;
    std::vector<Row> m_rows;
    double m_cellWidth = 1;
    double m_cellHeight = 1;
    double m_baseline = 0;
};
