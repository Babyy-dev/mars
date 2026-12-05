// The enlarged cursor's picture: the theme's own drawing of the current shape at the size it grows to (a hyprcursor theme's SVG drawn on demand, its PNGs or an Xcursor theme's larger images), or the shown image scaled when there are none.
#include "look.hpp"
#include "drawing.hpp"
#include "xcursor.hpp"

#include <drm_fourcc.h>

namespace mars_shake {

    using CursorManager   = Pointer::Cursor::CCursorManager;
    using SShapeName      = mars_hypr::SPrivate<struct ShapeName, std::string CursorManager::*>;
    using SThemeName      = mars_hypr::SPrivate<struct ThemeName, std::string CursorManager::*>;
    using SHyprcursor     = mars_hypr::SPrivate<struct HyprcursorManager, UP<Hyprcursor::CHyprcursorManager> CursorManager::*>;
    using SAnimationFrame = mars_hypr::SPrivate<struct AnimationFrame, int CursorManager::*>;
    using SOwnBuffer      = mars_hypr::SPrivate<struct OwnBuffer, bool CursorManager::*>;

}

template struct mars_hypr::SReach<mars_shake::SShapeName, &mars_shake::CursorManager::m_lastCursorName>;
template struct mars_hypr::SReach<mars_shake::SThemeName, &mars_shake::CursorManager::m_theme>;
template struct mars_hypr::SReach<mars_shake::SHyprcursor, &mars_shake::CursorManager::m_hyprcursor>;
template struct mars_hypr::SReach<mars_shake::SAnimationFrame, &mars_shake::CursorManager::m_currentAnimationFrame>;
template struct mars_hypr::SReach<mars_shake::SOwnBuffer, &mars_shake::CursorManager::m_ourBufferConnected>;

namespace mars_shake {

    constexpr double OWN_IMAGE_SLACK   = 1.02;
    constexpr double SMALLEST_DRAWN    = 16;
    constexpr double DRAWN_SIDE_STEP   = 1.41421356;
    constexpr double DRAWN_SIZE_BUDGET = 16.0 * 1024 * 1024;

    struct SFrame {
        std::vector<uint32_t> pixels;
        SPicture              picture;
    };

    struct SSize {
        std::vector<SFrame> frames;
    };

    struct SShape {
        std::string                             name;
        std::string                             theme;
        std::vector<SSize>                      sizes        = {};
        std::vector<std::vector<unsigned char>> drawings     = {};
        Vector2D                                hotspotShare = {};
    };

    std::optional<SShape> g_shape;

    std::string currentTheme() {
        const auto& THEME = Pointer::Cursor::mgr().get()->*reach(SThemeName{});
        if (!THEME.empty())
            return THEME;
        const char* env = getenv("XCURSOR_THEME");
        return env ? env : "default";
    }

    bool hyprcursorInUse() {
        static auto PUSEHYPRCURSOR = CConfigValue<Config::INTEGER>("cursor:enable_hyprcursor");
        const auto& MANAGER        = Pointer::Cursor::mgr().get()->*reach(SHyprcursor{});
        return *PUSEHYPRCURSOR && MANAGER && MANAGER->valid();
    }

    bool themeImageShown() {
        const auto& IMAGE  = Pointer::mgr()->currentCursorImage();
        auto*       CURSOR = Pointer::Cursor::mgr().get();
        return !IMAGE.surface && IMAGE.pBuffer && CURSOR->*reach(SOwnBuffer{}) && IMAGE.pBuffer == CURSOR->getCursorBuffer();
    }

    SFrame frameOf(SThemeFrame&& themeFrame) {
        SFrame frame;
        frame.picture.pixels  = {sc<double>(themeFrame.width), sc<double>(themeFrame.height)};
        frame.picture.hotspot = {sc<double>(themeFrame.hotX), sc<double>(themeFrame.hotY)};
        frame.pixels          = std::move(themeFrame.pixels);
        return frame;
    }

    void sortBySide(std::vector<SSize>& sizes) {
        std::ranges::sort(sizes, {}, [](const SSize& s) { return s.frames.front().picture.pixels.x; });
    }

    SShape loadXcursorShape(const std::string& name, const std::string& theme) {
        SShape shape{.name = name, .theme = theme};
        for (auto& themeSize : readThemeShape(name, theme)) {
            auto& size = shape.sizes.emplace_back();
            for (auto& themeFrame : themeSize)
                size.frames.push_back(frameOf(std::move(themeFrame)));
        }
        return shape;
    }

    Hyprcursor::SCursorRawShapeData rawShape(const std::string& name) {
        const auto& MANAGER = Pointer::Cursor::mgr().get()->*reach(SHyprcursor{});
        auto        raw     = MANAGER->getRawShapeData(name.c_str());
        if (raw.images.empty() && !raw.overridenBy.empty())
            raw = MANAGER->getRawShapeData(raw.overridenBy.c_str());
        return raw;
    }

    SShape loadHyprcursorShape(const std::string& name, const std::string& theme) {
        SShape shape{.name = name, .theme = theme};
        auto   raw = rawShape(name);
        if (raw.type == HC_DATA_SVG) {
            shape.hotspotShare = {raw.hotspotX, raw.hotspotY};
            for (auto& image : raw.images)
                shape.drawings.push_back(std::move(image.data));
            return shape;
        }
        for (auto& image : raw.images) {
            auto themeFrame = decodedPng(image.data, raw.hotspotX, raw.hotspotY);
            if (!themeFrame)
                return SShape{.name = name, .theme = theme};
            auto size = std::ranges::find_if(shape.sizes, [&](const SSize& s) { return s.frames.front().picture.pixels.x == themeFrame->width; });
            if (size == shape.sizes.end())
                size = shape.sizes.insert(shape.sizes.end(), SSize{});
            size->frames.push_back(frameOf(std::move(*themeFrame)));
        }
        sortBySide(shape.sizes);
        return shape;
    }

    SShape loadShape(const std::string& name, const std::string& theme) {
        return hyprcursorInUse() ? loadHyprcursorShape(name, theme) : loadXcursorShape(name, theme);
    }

    double drawnSide(double neededPx, size_t frames) {
        const double STEPS   = std::ceil(std::log(std::max(neededPx, SMALLEST_DRAWN) / SMALLEST_DRAWN) / std::log(DRAWN_SIDE_STEP));
        const double LARGEST = std::floor(std::sqrt(DRAWN_SIZE_BUDGET / 4 / sc<double>(frames)));
        return std::min(std::round(SMALLEST_DRAWN * std::pow(DRAWN_SIDE_STEP, STEPS)), LARGEST);
    }

    std::vector<SSize>::iterator drawnSize(double neededPx) {
        auto&        sizes = g_shape->sizes;
        const double SIDE  = drawnSide(neededPx, g_shape->drawings.size());
        if (const auto SEEN = std::ranges::find_if(sizes, [&](const SSize& s) { return s.frames.front().picture.pixels.x == SIDE; }); SEEN != sizes.end())
            return SEEN;
        SSize size;
        for (size_t i = 0; i < g_shape->drawings.size(); i++) {
            auto& frame           = size.frames.emplace_back();
            frame.picture.pixels  = {SIDE, SIDE};
            frame.picture.hotspot = g_shape->hotspotShare * SIDE;
        }
        sizes.push_back(std::move(size));
        sortBySide(sizes);
        return std::ranges::find_if(sizes, [&](const SSize& s) { return s.frames.front().picture.pixels.x == SIDE; });
    }

    bool frameDrawn(SFrame& frame, size_t index) {
        if (!frame.pixels.empty() || g_shape->drawings.empty())
            return true;
        const int SIDE  = sc<int>(frame.picture.pixels.x);
        auto      drawn = drawnSvg(g_shape->drawings.at(index), SIDE, g_shape->hotspotShare.x, g_shape->hotspotShare.y);
        if (!drawn)
            return false;
        frame.pixels = std::move(drawn->pixels);
        return true;
    }

    void prepareLook() {
        if (!themeImageShown())
            return;
        const auto& NAME  = Pointer::Cursor::mgr().get()->*reach(SShapeName{});
        const auto  THEME = currentTheme();
        if (g_shape && g_shape->name == NAME && g_shape->theme == THEME)
            return;
        g_shape = loadShape(NAME, THEME);
    }

    void releaseLook() {
        g_shape.reset();
    }

    const SPicture* pictureFor(double neededPx) {
        const bool DRAWS = g_shape && !g_shape->drawings.empty();
        if (!g_shape || (g_shape->sizes.empty() && !DRAWS) || !themeImageShown() || g_shape->name != Pointer::Cursor::mgr().get()->*reach(SShapeName{}))
            return nullptr;

        auto it = DRAWS ? drawnSize(neededPx) : std::ranges::find_if(g_shape->sizes, [&](const SSize& s) { return s.frames.front().picture.pixels.x >= neededPx * 0.98; });
        if (it == g_shape->sizes.end())
            it = std::prev(g_shape->sizes.end());

        const int    FRAME = Pointer::Cursor::mgr().get()->*reach(SAnimationFrame{});
        const size_t INDEX = sc<size_t>(std::max(FRAME, 0)) % it->frames.size();
        auto&        frame = it->frames.at(INDEX);
        if (!frame.picture.texture) {
            const auto PX  = frame.picture.pixels;
            auto       tex = frameDrawn(frame, INDEX) ? g_pHyprRenderer->createTexture(DRM_FORMAT_ARGB8888, rc<uint8_t*>(frame.pixels.data()), sc<uint32_t>(PX.x) * 4, PX) : nullptr;
            if (!tex || !tex->ok()) {
                g_shape->sizes.clear();
                g_shape->drawings.clear();
                return nullptr;
            }
            frame.picture.texture = std::move(tex);
            frame.pixels          = {};
        }
        return &frame.picture;
    }

    std::optional<SPlaced> placeCursor(const PHLMONITOR& mon, double scale) {
        const auto& IMAGE = Pointer::mgr()->currentCursorImage();
        const auto  BASE  = IMAGE.logicalSize();
        if (BASE.x <= 0 || BASE.y <= 0)
            return std::nullopt;

        const Vector2D POS      = Pointer::mgr()->untransformedPosition() - mon->m_position;
        const double   NEEDED   = BASE.x * scale * mon->m_scale;
        const bool     OWN_FITS = NEEDED <= IMAGE.size.x * OWN_IMAGE_SLACK;

        if (const auto* PICTURE = OWN_FITS ? nullptr : pictureFor(NEEDED)) {
            const double K = BASE.x * scale / PICTURE->pixels.x;
            return SPlaced{.texture = PICTURE->texture, .box = CBox{POS - PICTURE->hotspot * K, PICTURE->pixels * K}};
        }

        const auto TEXTURE = Pointer::mgr()->getCurrentCursorTexture();
        if (!TEXTURE)
            return std::nullopt;
        return SPlaced{.texture = TEXTURE, .box = CBox{POS - IMAGE.hotspot * scale, BASE * scale}};
    }

    CBox cursorBoxGlobal(double scale) {
        const auto& IMAGE = Pointer::mgr()->currentCursorImage();
        const auto  BASE  = IMAGE.logicalSize();
        const auto  BOX   = CBox{Pointer::mgr()->untransformedPosition() - IMAGE.hotspot * scale, BASE * scale};
        return BOX.copy().expand(4 + 0.1 * std::max(BASE.x, BASE.y) * scale);
    }

}
