// Scope (docs/SAVER.md): a beam sweeps the model's series, and what it drew fades behind it.

fn draw(model, config, frame) {
    let marks = [];
    let x = 0;
    while x < frame.width {
        marks.push(#{ mark: "line", x1: x, y1: 0, x2: x, y2: frame.height - 1, ink: ":", light: 0.18 });
        x += 10;
    }
    let y = 0;
    while y < frame.height {
        marks.push(#{ mark: "line", x1: 0, y1: y, x2: frame.width - 1, y2: y, ink: ".", light: 0.22 });
        y += 4;
    }
    let turns = frame.phase / config.sweep;
    marks.push(#{ mark: "trace", shift: frame.phase * 0.6, beam: turns - floor(turns), tail: 0.9 });
    marks
}
