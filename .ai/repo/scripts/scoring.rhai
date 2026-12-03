// The xmemory-compatible scorer (arXiv 2604.27906): precision, recall, F1 and exact-match
// accuracy over a run's reads. The rules are the benchmark's own, ported from its Node
// scorer, and upstream compatibility wins over any other convention of this repository.
//
// input:  #{ reads: [#{ prediction_facts_count, label_facts_count,
//                       false_positives: [..], false_negatives: [..],
//                       error: () or string }, ...] }
// output: #{ reads: [#{ p, r, exact, fp, fn } or #{ error }, ...],
//            scored, errors, exact, precision, recall, f1, accuracy }
//
// Per read: fp and fn are the lengths of their lists clamped by the counts; P = (pred - fp) /
// pred, 0 when nothing was predicted; R = (label - fn) / label, 1 when nothing was labelled;
// a read is exact when something was predicted and nothing was wrong or missing. The
// aggregate is micro: summed over the reads that carry no error, a read with an error being
// excluded from every sum and counted in `errors`. A negative count is an error of the run,
// not a score.

fn clamp(count, list) {
    let n = list.len();
    if n < count { n } else { count }
}

fn ratio(numerator, denominator, when_empty) {
    if denominator == 0 { when_empty } else { numerator.to_float() / denominator.to_float() }
}

let per_read = [];
let scored = 0;
let errors = 0;
let exact = 0;
let predicted = 0;
let predicted_right = 0;
let labelled = 0;
let labelled_found = 0;

for read in input.reads {
    if type_of(read.error) != "()" {
        errors += 1;
        per_read.push(#{ error: read.error });
        continue;
    }
    let pred = read.prediction_facts_count;
    let label = read.label_facts_count;
    if pred < 0 || label < 0 {
        throw `a read has a negative count: prediction_facts_count ${pred}, label_facts_count ${label}`;
    }
    let fp = clamp(pred, read.false_positives);
    let fneg = clamp(label, read.false_negatives);
    let is_exact = pred > 0 && fp == 0 && fneg == 0;

    scored += 1;
    if is_exact { exact += 1; }
    predicted += pred;
    predicted_right += pred - fp;
    labelled += label;
    labelled_found += label - fneg;

    per_read.push(#{
        p: ratio(pred - fp, pred, 0.0),
        r: ratio(label - fneg, label, 1.0),
        exact: is_exact,
        fp: fp,
        "fn": fneg,
    });
}

let precision = ratio(predicted_right, predicted, 0.0);
let recall = ratio(labelled_found, labelled, 1.0);
let f1 = if precision + recall == 0.0 { 0.0 } else { 2.0 * precision * recall / (precision + recall) };

#{
    reads: per_read,
    scored: scored,
    errors: errors,
    exact: exact,
    precision: precision,
    recall: recall,
    f1: f1,
    accuracy: ratio(exact, scored, 0.0),
}
