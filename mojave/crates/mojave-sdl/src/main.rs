//! SDL frontend. `mojave-sdl` opens one window and exits when that window closes.

fn main() {
    let code = mojave_sdl::run(
        std::env::args().skip(1),
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    std::process::exit(code);
}
