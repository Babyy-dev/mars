// mars-pinch: the monitor's overview cards (its workspaces in the shell's order) and whether the overview layer is on it.
#include "spaces.hpp"

namespace mars_pinch {

    namespace {

        int numberOf(const PHLWORKSPACE& ws) {
            const auto ID = ws ? ws->numberedID() : std::nullopt;
            return ID ? sc<int>(*ID) : 0;
        }

    }

    SRect activeSlot(const PHLMONITOR& mon) {
        std::vector<int> here;
        std::vector<int> elsewhere;
        for (const auto& ws : State::workspaceState()->workspaces()) {
            const int ID = numberOf(ws.lock());
            if (ID <= 0)
                continue;
            if (ws->m_monitor.lock() == mon)
                here.push_back(ID);
            else
                elsewhere.push_back(ID);
        }
        const int ACTIVE = numberOf(mon->m_activeWorkspace);

        const auto SLOT = pinch::slotOf(std::move(here), elsewhere, ACTIVE);
        const auto GRID = pinch::grid(SLOT.count, mon->m_size.x, mon->m_size.y, mon->m_size.x / mon->m_size.y);
        if (SLOT.index < 0 || SLOT.index >= sc<int>(GRID.rects.size()))
            return {0, 0, mon->m_size.x, mon->m_size.y};
        return GRID.rects[SLOT.index];
    }

    bool overviewShown(const PHLMONITOR& mon) {
        for (const auto& layer : mon->m_layerSurfaceLayers)
            for (const auto& ls : layer)
                if (Desktop::View::validMapped(ls) && ls->m_namespace == OVERVIEW_NAMESPACE)
                    return true;
        return false;
    }

}
