#include "mojave-qt/src/lib.rs.h"
#include "shell.h"

#include <QAction>
#include <QApplication>
#include <QImage>
#include <QKeyEvent>
#include <QMainWindow>
#include <QMdiArea>
#include <QMdiSubWindow>
#include <QMenu>
#include <QMenuBar>
#include <QPainter>
#include <QString>
#include <QTimer>

namespace {

std::uint32_t pack(QRgb color) {
    return (static_cast<std::uint32_t>(qAlpha(color)) << 24) |
           (static_cast<std::uint32_t>(qBlue(color)) << 16) |
           (static_cast<std::uint32_t>(qGreen(color)) << 8) |
           static_cast<std::uint32_t>(qRed(color));
}

class ScreenWidget : public QWidget {
public:
    ScreenWidget(mojave_qt::Host* host, QWidget* parent) : QWidget(parent), host(host) {
        setFocusPolicy(Qt::StrongFocus);
        setFixedSize(static_cast<int>(host->width()), static_cast<int>(host->height()));
    }

protected:
    void paintEvent(QPaintEvent*) override {
        rust::Vec<std::uint8_t> bytes = host->pixels();
        auto width = static_cast<int>(host->width());
        auto height = static_cast<int>(host->height());
        QImage image(
            bytes.data(), width, height, width * 4, QImage::Format_RGBA8888);
        QPainter painter(this);
        painter.drawImage(0, 0, image);
    }

    void keyPressEvent(QKeyEvent* event) override {
        if (event->key() == Qt::Key_F12) {
            if (!event->isAutoRepeat()) {
                host->reset();
            }
            return;
        }
        if (!event->isAutoRepeat()) {
            deliver(event->key(), true);
            for (QChar ch : event->text()) {
                host->typed_char(static_cast<std::uint32_t>(ch.unicode()));
            }
        }
    }

    void keyReleaseEvent(QKeyEvent* event) override {
        if (event->key() == Qt::Key_F12 || event->isAutoRepeat()) {
            return;
        }
        deliver(event->key(), false);
    }

    void deliver(int key, bool down) {
        std::uint16_t id = mojave_qt::host_key_from_qt(static_cast<std::uint32_t>(key));
        if (id == 0xFFFF) {
            return;
        }
        if (down) {
            host->key_down(id);
        } else {
            host->key_up(id);
        }
    }

private:
    mojave_qt::Host* host;
};

}  // namespace

namespace mojave_qt {

struct Shell::Inner {
    explicit Inner(std::unique_ptr<QApplication> app, rust::Box<Host> host)
        : app(std::move(app)), host(std::move(host)) {}

    std::unique_ptr<QApplication> app;
    QMainWindow* window = nullptr;
    ScreenWidget* screen = nullptr;
    rust::Box<Host> host;
};

Shell::~Shell() {
    delete inner->window;
    delete inner;
}

void Shell::present() {
    inner->window->show();
    inner->screen->setFocus();
    inner->app->processEvents();
}

bool Shell::widget_visible() const {
    return inner->window->isVisible() && inner->screen->isVisible();
}

std::uint32_t Shell::widget_width() const {
    return static_cast<std::uint32_t>(inner->screen->width());
}

std::uint32_t Shell::widget_height() const {
    return static_cast<std::uint32_t>(inner->screen->height());
}

std::uint32_t Shell::widget_pixel(std::uint32_t x, std::uint32_t y) const {
    QImage image(inner->screen->size(), QImage::Format_RGBA8888);
    image.fill(Qt::red);
    inner->screen->render(&image);
    if (static_cast<int>(x) >= image.width() || static_cast<int>(y) >= image.height()) {
        return 0;
    }
    return pack(image.pixel(static_cast<int>(x), static_cast<int>(y)));
}

void Shell::press_key(std::uint16_t key, rust::Str text) {
    QString letters = QString::fromUtf8(text.data(), static_cast<int>(text.size()));
    QKeyEvent event(QEvent::KeyPress, key, Qt::NoModifier, letters);
    QApplication::sendEvent(inner->screen, &event);
}

void Shell::release_key(std::uint16_t key) {
    QKeyEvent event(QEvent::KeyRelease, key, Qt::NoModifier);
    QApplication::sendEvent(inner->screen, &event);
}

void Shell::press_f12() {
    QKeyEvent down(QEvent::KeyPress, Qt::Key_F12, Qt::NoModifier);
    QApplication::sendEvent(inner->screen, &down);
    QKeyEvent up(QEvent::KeyRelease, Qt::Key_F12, Qt::NoModifier);
    QApplication::sendEvent(inner->screen, &up);
}

bool Shell::choose_reset() {
    for (QAction* top : inner->window->menuBar()->actions()) {
        QMenu* menu = top->menu();
        if (top->text() != QStringLiteral("Machine") || menu == nullptr) {
            continue;
        }
        for (QAction* action : menu->actions()) {
            if (action->text() == QStringLiteral("Reset")) {
                action->trigger();
                return true;
            }
        }
    }
    return false;
}

bool Shell::select_machine(rust::Str id) {
    bool started = inner->host->start_machine(id);
    if (started) {
        inner->screen->setFixedSize(
            static_cast<int>(inner->host->width()), static_cast<int>(inner->host->height()));
        inner->screen->update();
    }
    return started;
}

void Shell::tick() {
    inner->host->frame();
    inner->screen->update();
    inner->app->processEvents();
}

void Shell::exec() {
    inner->window->show();
    while (inner->window->isVisible()) {
        inner->host->frame();
        inner->screen->update();
        int wait = inner->host->running() ? 0 : 16;
        inner->app->processEvents(QEventLoop::AllEvents, wait);
    }
}

std::unique_ptr<Shell> open_shell(rust::Box<mojave_qt::Host> host, bool offscreen) {
    if (offscreen) {
        qputenv("QT_QPA_PLATFORM", "offscreen");
    }
    static int argc = 1;
    static char arg0[] = "mojave-qt";
    static char* argv[] = {arg0, nullptr};
    auto app = std::make_unique<QApplication>(argc, argv);
    auto* owned = new Shell;
    owned->inner = new Shell::Inner(std::move(app), std::move(host));

    auto* window = new QMainWindow;
    window->setWindowTitle("mojave");
    auto* mdi = new QMdiArea(window);
    window->setCentralWidget(mdi);
    auto* screen = new ScreenWidget(owned->inner->host.operator->(), nullptr);
    auto* sub = mdi->addSubWindow(screen);
    sub->setWindowTitle("main");
    sub->setWindowFlags(sub->windowFlags() & ~Qt::WindowCloseButtonHint);
    sub->show();

    auto* menu = window->menuBar()->addMenu("Machine");
    for (const auto& id : owned->inner->host->machine_ids()) {
        QString name = QString::fromStdString(std::string(id));
        QAction* action = menu->addAction(name);
        QObject::connect(action, &QAction::triggered, window, [owned, name] {
            QByteArray bytes = name.toUtf8();
            owned->select_machine(rust::Str(bytes.constData(), bytes.size()));
        });
    }
    menu->addSeparator();
    QAction* reset = menu->addAction(QStringLiteral("Reset"));
    QObject::connect(reset, &QAction::triggered, window, [owned] {
        owned->inner->host->reset();
    });

    owned->inner->window = window;
    owned->inner->screen = screen;
    window->show();
    return std::unique_ptr<Shell>(owned);
}

}  // namespace mojave_qt
