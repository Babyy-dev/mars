#pragma once

#include <QObject>
#include <QStringList>
#include <QThread>
#include <QtQml/qqmlregistration.h>
#include <memory>

#include "answer.h"
#include "newestrequest.h"
#include "variablestore.h"
#include "vocabulary.h"

class Evaluator;
struct Request;

class Engine : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(Angle angle READ angle WRITE setAngle NOTIFY angleChanged)
    Q_PROPERTY(NumberFormat numberFormat READ numberFormat WRITE setNumberFormat NOTIFY
                   numberFormatChanged)
    Q_PROPERTY(int precision READ precision WRITE setPrecision NOTIFY precisionChanged)
    Q_PROPERTY(int decimals READ decimals WRITE setDecimals NOTIFY decimalsChanged)
    Q_PROPERTY(Answer live READ live NOTIFY liveChanged)
    Q_PROPERTY(VariableList *variables READ variables CONSTANT)
    Q_PROPERTY(Vocabulary *vocabulary READ vocabulary CONSTANT)
    Q_PROPERTY(QStringList freeLetters READ freeLetters NOTIFY variablesChanged)
    Q_PROPERTY(QString memory READ memory NOTIFY variablesChanged)
public:
    enum class Angle { Degrees, Radians, Gradians };
    Q_ENUM(Angle)
    enum class NumberFormat { Normal, Fixed, Scientific, Engineering };
    Q_ENUM(NumberFormat)

    explicit Engine(QObject *parent = nullptr);
    ~Engine() override;

    Angle angle() const { return m_angle; }
    void setAngle(Angle angle);
    NumberFormat numberFormat() const { return m_numberFormat; }
    void setNumberFormat(NumberFormat numberFormat);
    int precision() const { return m_precision; }
    void setPrecision(int precision);
    int decimals() const { return m_decimals; }
    void setDecimals(int decimals);
    const Answer &live() const { return m_live; }
    VariableList *variables() { return &m_variables; }
    Vocabulary *vocabulary() { return &m_vocabulary; }
    void setFetchesRates(bool fetches);
    const QStringList &freeLetters() const { return m_freeLetters; }
    const QString &memory() const { return m_memory; }

    Q_INVOKABLE void evaluate(const QString &text);
    Q_INVOKABLE void commit(const QString &text);
    Q_INVOKABLE void cancel();
    Q_INVOKABLE void store(const QString &name, const QString &expression);
    Q_INVOKABLE void addToMemory(const QString &expression);
    Q_INVOKABLE void subtractFromMemory(const QString &expression);
    Q_INVOKABLE void deleteVariable(const QString &name);

Q_SIGNALS:
    void angleChanged();
    void numberFormatChanged();
    void precisionChanged();
    void decimalsChanged();
    void liveChanged();
    void variablesChanged();
    void committed(const Answer &answer);
    void commitRenewed(const Answer &answer);
    void stored(const QString &name);
    void storeFailed(const QString &name, const QString &reason);
    void deleteFailed(const QString &reason);

private:
    static constexpr int kDefaultPrecision = 12;
    static constexpr int kDefaultDecimals = 2;

    Request requestFor(RequestKind kind, const QString &text) const;
    void changeMemory(MemoryChange change, const QString &expression);
    void ask(Request request);
    void receive(const Request &request, const Answer &answer);
    void list(const VariablesSnapshot &snapshot);

    Angle m_angle = Angle::Degrees;
    NumberFormat m_numberFormat = NumberFormat::Normal;
    int m_precision = kDefaultPrecision;
    int m_decimals = kDefaultDecimals;
    Answer m_live;
    VariableList m_variables;
    Vocabulary m_vocabulary;
    QStringList m_freeLetters;
    QString m_memory;
    quint64 m_lastSerial = 0;
    NewestRequest m_newest;
    QThread m_thread;
    std::unique_ptr<Evaluator> m_evaluator;
};
