// A hyprcursor theme's frames made into pixels: SVG drawn at any side, PNG decoded; kept apart from Hyprland's headers, which clash with glib's.
#include "drawing.hpp"

#include <cairo.h>
#include <librsvg/rsvg.h>

#include <cmath>
#include <cstring>

namespace mars_shake {

    namespace {

        SThemeFrame framed(cairo_surface_t* surface, double hotShareX, double hotShareY) {
            cairo_surface_flush(surface);
            const int   WIDTH  = cairo_image_surface_get_width(surface);
            const int   HEIGHT = cairo_image_surface_get_height(surface);
            const int   STRIDE = cairo_image_surface_get_stride(surface);
            const auto* ROWS   = cairo_image_surface_get_data(surface);
            SThemeFrame frame{
                .width  = WIDTH,
                .height = HEIGHT,
                .hotX   = static_cast<int>(std::lround(hotShareX * WIDTH)),
                .hotY   = static_cast<int>(std::lround(hotShareY * HEIGHT)),
                .pixels = std::vector<uint32_t>(static_cast<size_t>(WIDTH) * HEIGHT),
            };
            for (int y = 0; y < HEIGHT; y++)
                std::memcpy(frame.pixels.data() + static_cast<size_t>(y) * WIDTH, ROWS + static_cast<size_t>(y) * STRIDE, static_cast<size_t>(WIDTH) * 4);
            return frame;
        }

        std::optional<SThemeFrame> framedIfMade(cairo_surface_t* surface, bool made, double hotShareX, double hotShareY) {
            std::optional<SThemeFrame> frame;
            if (made && cairo_surface_status(surface) == CAIRO_STATUS_SUCCESS && cairo_image_surface_get_format(surface) == CAIRO_FORMAT_ARGB32)
                frame = framed(surface, hotShareX, hotShareY);
            cairo_surface_destroy(surface);
            return frame;
        }

        struct SPngBytes {
            const std::vector<unsigned char>& bytes;
            size_t                            read = 0;
        };

        cairo_status_t pngBytesRead(void* closure, unsigned char* into, unsigned int length) {
            auto* png = static_cast<SPngBytes*>(closure);
            if (png->bytes.size() - png->read < length)
                return CAIRO_STATUS_READ_ERROR;
            std::memcpy(into, png->bytes.data() + png->read, length);
            png->read += length;
            return CAIRO_STATUS_SUCCESS;
        }

    }

    std::optional<SThemeFrame> drawnSvg(const std::vector<unsigned char>& svg, int side, double hotShareX, double hotShareY) {
        GError*     error  = nullptr;
        RsvgHandle* handle = rsvg_handle_new_from_data(svg.data(), svg.size(), &error);
        if (!handle) {
            g_clear_error(&error);
            return std::nullopt;
        }
        cairo_surface_t*    surface  = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, side, side);
        cairo_t*            cairo    = cairo_create(surface);
        const RsvgRectangle VIEWPORT = {.x = 0, .y = 0, .width = static_cast<double>(side), .height = static_cast<double>(side)};
        const bool          DRAWN    = rsvg_handle_render_document(handle, cairo, &VIEWPORT, &error);
        cairo_destroy(cairo);
        g_object_unref(handle);
        g_clear_error(&error);
        return framedIfMade(surface, DRAWN, hotShareX, hotShareY);
    }

    std::optional<SThemeFrame> decodedPng(const std::vector<unsigned char>& png, double hotShareX, double hotShareY) {
        SPngBytes bytes{.bytes = png};
        return framedIfMade(cairo_image_surface_create_from_png_stream(pngBytesRead, &bytes), true, hotShareX, hotShareY);
    }

}
