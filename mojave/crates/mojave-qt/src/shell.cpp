#include "mojave-qt/src/lib.rs.h"
#include "shell.h"

#include <QAction>
#include <QApplication>
#include <QEvent>
#include <QImage>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QMainWindow>
#include <QMdiArea>
#include <QMdiSubWindow>
#include <QMenu>
#include <QMenuBar>
#include <QMouseEvent>
#include <QPainter>
#include <QRect>
#include <QSizePolicy>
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
        setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
        setAttribute(Qt::WA_InputMethodEnabled, false);
        applyFramebufferSize();
    }

    void applyFramebufferSize() {
        auto width = static_cast<int>(host->width());
        auto height = static_cast<int>(host->height());
        setMinimumSize(width, height);
        if (this->width() < width || this->height() < height) {
            resize(width, height);
        }
    }

protected:
    void paintEvent(QPaintEvent*) override {
        rust::Vec<std::uint8_t> bytes = host->pixels();
        auto width = static_cast<int>(host->width());
        auto height = static_cast<int>(host->height());
        QImage image(
            bytes.data(), width, height, width * 4, QImage::Format_RGBA8888);
        mojave_qt::FitRect dest = mojave_qt::fit_framebuffer(
            host->width(),
            host->height(),
            static_cast<std::uint32_t>(this->width()),
            static_cast<std::uint32_t>(this->height()));
        QPainter painter(this);
        painter.fillRect(rect(), Qt::black);
        painter.setRenderHint(QPainter::SmoothPixmapTransform, false);
        painter.drawImage(
            QRect(
                static_cast<int>(dest.x),
                static_cast<int>(dest.y),
                static_cast<int>(dest.width),
                static_cast<int>(dest.height)),
            image);
    }

    void mousePressEvent(QMouseEvent* event) override {
        setFocus(Qt::MouseFocusReason);
        QWidget::mousePressEvent(event);
    }

    void inputMethodEvent(QInputMethodEvent*) override {}

    void keyPressEvent(QKeyEvent* event) override {
        if (event->key() == Qt::Key_F12) {
            if (!event->isAutoRepeat()) {
                host->reset();
            }
            event->accept();
            return;
        }
        if (!event->isAutoRepeat() &&
            event->key() == Qt::Key_C &&
            (event->modifiers() & Qt::ControlModifier)) {
            host->tty_break();
            event->accept();
            return;
        }
        if (!event->isAutoRepeat()) {
            deliver(event->key(), true);
        }
        const QString text = event->text();
        for (const QChar ch : text) {
            host->typed_char(static_cast<std::uint32_t>(ch.unicode()));
        }
        event->accept();
    }

    void keyReleaseEvent(QKeyEvent* event) override {
        if (event->key() == Qt::Key_F12 || event->isAutoRepeat()) {
            event->accept();
            return;
        }
        if (event->key() == Qt::Key_C) {
            host->release_break();
        }
        deliver(event->key(), false);
        event->accept();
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

class ForwardKeys : public QObject {
public:
    ForwardKeys(ScreenWidget* screen, QObject* parent) : QObject(parent), screen(screen) {}

protected:
    bool eventFilter(QObject* watched, QEvent* event) override {
        if (event->type() != QEvent::KeyPress && event->type() != QEvent::KeyRelease) {
            return QObject::eventFilter(watched, event);
        }
        if (QApplication::activePopupWidget() != nullptr || watched == screen) {
            return false;
        }
        auto* key = static_cast<QKeyEvent*>(event);
        if (key->modifiers() & Qt::AltModifier) {
            return false;
        }
        QApplication::sendEvent(screen, event);
        return true;
    }

private:
    ScreenWidget* screen;
};

}  // namespace

namespace mojave_qt {

struct Shell::Inner {
    explicit Inner(std::unique_ptr<QApplication> app, rust::Box<Host> host)
        : app(std::move(app)), host(std::move(host)) {}

    std::unique_ptr<QApplication> app;
    QMainWindow* window = nullptr;
    QMdiSubWindow* sub = nullptr;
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

void Shell::resize_widget(std::uint32_t width, std::uint32_t height) {
    QSize contents(static_cast<int>(width), static_cast<int>(height));
    if (inner->sub != nullptr) {
        inner->sub->showNormal();
        QSize extra = inner->sub->size() - inner->screen->size();
        inner->sub->resize(contents + extra);
    }
    inner->screen->resize(contents);
    inner->app->processEvents();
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
        inner->screen->applyFramebufferSize();
        inner->screen->update();
        inner->screen->setFocus(Qt::OtherFocusReason);
    }
    return started;
}

void Shell::tick() {
    if (inner->host->host_quit()) {
        inner->window->close();
    }
    inner->host->frame();
    inner->screen->update();
    inner->app->processEvents();
}

void Shell::exec() {
    inner->window->show();
    inner->screen->setFocus(Qt::OtherFocusReason);
    while (inner->window->isVisible()) {
        if (inner->host->host_quit()) {
            inner->window->close();
            break;
        }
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
    sub->setFocusProxy(screen);
    auto* keys = new ForwardKeys(screen, window);
    window->installEventFilter(keys);
    mdi->installEventFilter(keys);
    sub->installEventFilter(keys);
    owned->inner->app->installEventFilter(keys);
    if (!offscreen) {
        int frame_w = static_cast<int>(owned->inner->host->width());
        int frame_h = static_cast<int>(owned->inner->host->height());
        window->resize(frame_w * 2 + 48, frame_h * 2 + 96);
        sub->showMaximized();
    } else {
        sub->show();
    }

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
    owned->inner->sub = sub;
    owned->inner->screen = screen;
    window->show();
    return std::unique_ptr<Shell>(owned);
}

}  // namespace mojave_qt
