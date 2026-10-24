#pragma once

#include <cstdint>
#include <memory>

#include "rust/cxx.h"

namespace mojave_qt {
class Host;

class Shell {
public:
    ~Shell();
    void present();
    bool widget_visible() const;
    std::uint32_t widget_width() const;
    std::uint32_t widget_height() const;
    std::uint32_t widget_pixel(std::uint32_t x, std::uint32_t y) const;
    void resize_widget(std::uint32_t width, std::uint32_t height);
    void press_key(std::uint16_t key, rust::Str text);
    void release_key(std::uint16_t key);
    void press_f12();
    bool choose_reset();
    bool select_machine(rust::Str id);
    void tick();
    void exec();

    friend std::unique_ptr<Shell> open_shell(rust::Box<Host> host, bool offscreen);

private:
    struct Inner;
    Inner* inner = nullptr;
};

std::unique_ptr<Shell> open_shell(rust::Box<Host> host, bool offscreen);
}  // namespace mojave_qt
