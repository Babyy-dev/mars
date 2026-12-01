#include "evaluator.h"

#include <libqalculate/qalculate.h>
#include <utility>

#include "calculation.h"
#include "calculatorwords.h"
#include "exchangerates.h"
#include "matrixfunctions.h"
#include "newestrequest.h"
#include "ratesdownload.h"
#include "resultforms.h"
#include "tex.h"
#include "variablestore.h"

using namespace Qt::StringLiterals;

namespace {

const QString kEmptyBlank = u"empty blank"_s;
const QString kVariablesNotSaved = u"Variables could not be saved"_s;

KnownVariable *addedAns(Calculator &calculator)
{
    auto *ans = new KnownVariable("Temporary", "ans", MathStructure(0), "Last Answer", false);
    calculator.addVariable(ans);
    ans->addName("Ans");
    return ans;
}

Answer failed(const Request &request, const Failure &failure)
{
    return {.expression = request.text, .error = failure.error, .errorPosition = failure.position};
}

Answer stopped(const Request &request)
{
    return failed(request, {u"stopped"_s});
}

Answer withBlanks(const Request &request, const QString &tex)
{
    Answer answer{.expression = request.text, .tex = tex};
    if (request.kind == RequestKind::Live)
        return answer;
    answer.error = kEmptyBlank;
    answer.errorPosition = int(request.text.indexOf(kBlank));
    return answer;
}

}

Evaluator::Evaluator(NewestRequest &newest)
    : m_newest(newest)
{
}

Evaluator::~Evaluator() = default;

void Evaluator::load()
{
    m_calculator = std::make_unique<Calculator>();
    m_calculator->useDecimalPoint();
    m_calculator->setExchangeRatesWarningEnabled(false);
    m_calculator->loadExchangeRates();
    if (!m_calculator->loadGlobalDefinitions())
        qWarning("calculator: libqalculate's global definitions did not load");
    m_calculator->loadLocalDefinitions();
    addMatrixFunctions(*m_calculator);
    m_ans = addedAns(*m_calculator);
    Q_EMIT variablesListed(variablesSnapshot(*m_calculator));
    Q_EMIT wordsListed(calculatorWords(*m_calculator));
}

void Evaluator::unload()
{
    m_ratesDownload.reset();
    m_ans = nullptr;
    m_calculator.reset();
}

void Evaluator::answer(const Request &request)
{
    Q_EMIT answered(request, answerTo(request));
}

void Evaluator::store(const QString &name, const Request &request)
{
    if (const auto problem = variableNameProblem(*m_calculator, name)) {
        Q_EMIT storeFailed(name, *problem);
        return;
    }
    if (request.text.contains(kBlank)) {
        Q_EMIT storeFailed(name, kEmptyBlank);
        return;
    }
    const Calculation calculated = calculation(*m_calculator, request);
    if (calculated.failure) {
        Q_EMIT storeFailed(name, calculated.failure->error);
        return;
    }
    keepVariable(*m_calculator, name, calculated.value);
    if (!relistedAndSaved()) {
        Q_EMIT storeFailed(name, kVariablesNotSaved);
        return;
    }
    Q_EMIT stored(name);
}

void Evaluator::changeMemory(MemoryChange change, Request request)
{
    const QString amount = u"("_s + request.text + u")"_s;
    const QString memory = hasVariable(*m_calculator, kMemoryName) ? kMemoryName : u"0"_s;
    request.text = memory + (change == MemoryChange::Add ? u" + "_s : u" - "_s) + amount;
    store(kMemoryName, request);
}

void Evaluator::deleteVariable(const QString &name)
{
    if (destroyVariable(*m_calculator, name) && !relistedAndSaved())
        Q_EMIT deleteFailed(kVariablesNotSaved);
}

bool Evaluator::relistedAndSaved()
{
    Q_EMIT variablesListed(variablesSnapshot(*m_calculator));
    Q_EMIT wordsListed(calculatorWords(*m_calculator));
    return saveVariables(*m_calculator);
}

Answer Evaluator::answerTo(const Request &request)
{
    if (request.text.trimmed().isEmpty())
        return {.expression = request.text};
    if (!m_newest.startIfCurrent(*m_calculator, request.kind, request.serial))
        return stopped(request);
    m_calculator->resetExchangeRatesUsed();
    const Calculation calculated = calculation(*m_calculator, request);
    const int ratesUsed = m_calculator->exchangeRatesUsed();
    const bool aborted = m_calculator->aborted();
    m_newest.finish(*m_calculator);
    if (aborted)
        return stopped(request);
    if (request.text.contains(kBlank))
        return withBlanks(request, calculated.tex);
    if (calculated.failure)
        return failed(request, *calculated.failure);
    if (request.kind == RequestKind::Commit)
        m_ans->set(calculated.value);
    m_answerWithRates = ratesUsed > 0 ? std::optional(request) : std::nullopt;
    Answer answer = described(request, calculated);
    answer.ratesDate = ratesDate(*m_calculator, ratesUsed);
    askForFreshRates(ratesUsed);
    return answer;
}

void Evaluator::setFetchesRates(bool fetches)
{
    m_fetchesRates = fetches;
}

void Evaluator::askForFreshRates(int sourcesUsed)
{
    if (!m_fetchesRates || m_ratesDownload || !ratesStale(*m_calculator, sourcesUsed))
        return;
    QList<RatesFile> files = ratesFiles(*m_calculator, sourcesUsed);
    if (m_ratesTries.allTriedLately(files))
        return;
    m_ratesTries.markTried(files);
    m_ratesDownload = std::make_unique<RatesDownload>(std::move(files));
    connect(m_ratesDownload.get(), &RatesDownload::finished, this,
            &Evaluator::loadDownloadedRates, Qt::QueuedConnection);
    QMetaObject::invokeMethod(m_ratesDownload.get(), &RatesDownload::start, Qt::QueuedConnection);
}

void Evaluator::loadDownloadedRates(bool saved)
{
    m_ratesDownload.reset();
    if (saved && m_calculator->loadExchangeRates())
        renewAnswerWithRates();
}

void Evaluator::renewAnswerWithRates()
{
    const std::optional<Request> request = std::exchange(m_answerWithRates, std::nullopt);
    if (!request)
        return;
    if (request->kind == RequestKind::Live) {
        answer(*request);
        return;
    }
    const Answer renewed = answerTo(*request);
    if (renewed.error.isEmpty())
        Q_EMIT commitRenewed(renewed);
}

Answer Evaluator::described(const Request &request, const Calculation &calculation) const
{
    const ResultForms forms = resultForms(calculation.value, calculation.printing);
    const Grid grid = gridOf(calculation.value, calculation.printing);
    return {.expression = request.text,
            .result = forms.result,
            .exact = forms.exact,
            .approximate = forms.approximate,
            .tex = calculation.tex,
            .rows = grid.rows,
            .columns = grid.columns,
            .cells = grid.cells};
}
