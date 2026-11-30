// Reading a cursor theme's drawings of one shape at every size it has; kept apart from Hyprland's headers, which clash with Xlib's.
#include "xcursor.hpp"

#include <X11/Xcursor/Xcursor.h>

#include <algorithm>
#include <array>

namespace mars_shake {

    constexpr std::array REQUESTED_SIZES = {24, 32, 48, 64, 72, 96, 128, 192, 256};

    ThemeSize readSize(const XcursorImages* images) {
        ThemeSize size;
        for (int i = 0; i < images->nimage; i++) {
            const auto* IMAGE = images->images[i];
            size.push_back({
                .width  = static_cast<int>(IMAGE->width),
                .height = static_cast<int>(IMAGE->height),
                .hotX   = static_cast<int>(IMAGE->xhot),
                .hotY   = static_cast<int>(IMAGE->yhot),
                .pixels = std::vector<uint32_t>(IMAGE->pixels, IMAGE->pixels + static_cast<size_t>(IMAGE->width) * IMAGE->height),
            });
        }
        return size;
    }

    std::vector<ThemeSize> readThemeShape(const std::string& name, const std::string& theme) {
        std::vector<ThemeSize> sizes;
        for (const int REQUESTED : REQUESTED_SIZES) {
            auto* images = XcursorLibraryLoadImages(name.c_str(), theme.c_str(), REQUESTED);
            if (!images)
                continue;
            const bool USABLE = images->nimage > 0 && images->images[0]->width > 0 && images->images[0]->height > 0;
            const bool SEEN   = USABLE && std::ranges::any_of(sizes, [&](const ThemeSize& s) { return s.front().width == static_cast<int>(images->images[0]->width); });
            if (USABLE && !SEEN)
                sizes.push_back(readSize(images));
            XcursorImagesDestroy(images);
        }
        std::ranges::sort(sizes, {}, [](const ThemeSize& s) { return s.front().width; });
        return sizes;
    }

}
