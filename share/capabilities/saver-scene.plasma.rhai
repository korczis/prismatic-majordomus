// Plasma (docs/SAVER.md): four waves that drift through one another; the host colours them.

fn draw(model, config, frame) {
    let t = frame.phase * 0.8;
    let k = 1.0 / config.scale;
    [#{
        mark: "field",
        waves: [
            #{ x: 0.09 * k, phase: t },
            #{ y: 0.13 * k, phase: -1.3 * t },
            #{ x: 0.06 * k, y: 0.06 * k, phase: 0.7 * t },
            #{
                ring: 0.11 * k,
                cx: frame.width * (0.5 - 0.25 * sin(t * 0.3)),
                cy: frame.height * (0.5 - 0.25 * cos(t * 0.4)),
                phase: -1.1 * t,
            },
        ],
    }]
}
