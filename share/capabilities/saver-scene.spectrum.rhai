// Spectrum (docs/SAVER.md): as many numbers as fit with every figure whole.

fn draw(model, config, frame) {
    let marks = [];
    let room = frame.width - 2;
    let count = model.bands.len();
    let slot = 0;
    // a narrow screen shows fewer bars, never a number cut to a smaller one
    while count > 0 {
        slot = room / count;
        let widest = 0;
        for i in 0..count {
            widest = max(widest, model.bands[i].width);
        }
        if slot > widest && slot >= 2 { break; }
        count -= 1;
    }
    for i in 0..count {
        let band = model.bands[i];
        let swing = (1.0 + sin(frame.phase * 2.3 + i * 0.7)) / 2.0;
        marks.push(#{
            mark: "bar",
            of: band.of,
            x: 1 + i * slot,
            width: min(slot - 1, 16),
            level: band.level * (1.0 - config.sway * swing),
            cap: band.level,
        });
    }
    marks
}
