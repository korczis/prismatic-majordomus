// The smallest script that reaches the repository: it reads the repository through a
// capability and shows that a call above its grant is refused rather than run.
//
// input:  #{} (nothing is read from it)
// output: #{ read, objects, refused, reason }

let info = cap("repository.info", #{});
let write = cap("plan.transition", #{});

#{
    read: info.ok,
    objects: if info.ok { info.value.objects } else { () },
    refused: !write.ok,
    reason: write.error,
}
