#pragma once
// Placeholder card state: the cards, their animation and the frame listener that repaints them.
#include "common.hpp"

namespace mars_hyprskeleton {

struct SCard {
    std::string                  token;
    PHLWORKSPACEREF              workspace;
    CBox                         box;
    bool                         mars = false;
    bool                         floating = false;
    bool                         landing = false;
    Time::steady_tp              bornAt;
    std::optional<Time::steady_tp> leaveAt;
    PHLWINDOWREF                 handoff;
    bool                         claimed = false;
    std::string                  letter;
    SP<Hyprgraphics::CCairoSurface> iconPixels;
    double                       iconScale = 0;
    SP<Render::ITexture>         iconTex, letterTex, captionTex;
    double                       textScale = 0;
    std::string                  caption;
    Time::steady_tp              captionAt;
    bool                         settledFrameOwed = true;
    PHLANIMVAR<float>            focus;
};

inline std::vector<SP<SCard>> g_cards;
inline CHyprSignalListener       g_stageListener;

void damageCard(const SCard& c);

struct SPresence {
    double scale;
    double alpha;
};

SPresence presence(const SCard& c, const Time::steady_tp& now);
double handoffAlpha(const SCard& c);
void ensureStageListener();
void startLeaving(const SP<SCard>& card);
void liftOpenStyle(const SCard& c);
void dropCard(const SP<SCard>& card);
SP<SCard> cardFor(const std::string& token);
bool handingOff();

}
