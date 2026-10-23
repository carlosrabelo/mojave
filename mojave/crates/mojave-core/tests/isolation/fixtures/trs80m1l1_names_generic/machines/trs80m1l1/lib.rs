fn boot_trs80m1l1() {
    let _core = z80::step;
    let _status = port::read;
    let _base = memory::load;
}
