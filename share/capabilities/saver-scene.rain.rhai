// Rain (docs/SAVER.md): a column belongs to one answer for one fall, then is dealt another.
//
// Nothing is remembered between frames: which fall a column is in, whose it is and how far it
// has come all follow from the phase, so any frame can be drawn on its own.

fn pace(verdict) {
    switch verdict {
        "fail" => 22.0,
        "warn" => 16.0,
        "ok" => 12.0,
        "signal" => 26.0,
        _ => 8.0,
    }
}

fn draw(model, config, frame) {
    let marks = [];
    let cards = model.deck.len();
    if cards == 0 { return marks; }
    let tail = max(2.0, frame.height * config.tail);
    let way = frame.height + tail;
    for x in 0..frame.width {
        // each column starts its falls at a time of its own, and rests between them
        let period = way / 10.0 / config.density * (0.7 + 0.6 * noise(frame.seed, x));
        let turns = frame.phase / period + noise(frame.seed + 1, x);
        let fall = turns.to_int();
        let card = model.deck[(noise(frame.seed + 2 + x, fall) * cards).to_int()];
        let y = (turns - fall) * period * pace(card.verdict);
        if y < way {
            marks.push(#{ mark: "drop", of: card.of, x: x, y: y, tail: tail });
        }
    }
    for news in model.signals {
        let y = (frame.phase - news.since) * pace("signal");
        if y < way {
            let x = (noise(frame.seed, (news.since * 1000.0).to_int() + news.length) * frame.width).to_int();
            marks.push(#{ mark: "drop", of: news.of, x: x, y: y, tail: tail });
        }
    }
    marks
}
