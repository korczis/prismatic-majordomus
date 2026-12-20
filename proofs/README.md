# Proofs

Models, in Lean 4, of the decisions a mistake would cost most in. Each file says which code it
models. A model is not the code: each prints a table of decisions, the table is committed under
`tables/`, and a Rust test holds the code to it.

| model | what is proved | the code | the test |
|---|---|---|---|
| `Admission.lean` | a script's call is admitted only if it reads, however deep; no definition is admitted over something unknown, so none through itself | `capability/executor.rs`, `capability/scripted.rs` | `a_ceiling_admits_as_the_model_that_is_proved` |
| `Flash.lean` | two opposing swings of one tile are at least 334 ms apart whatever is drawn; a fourth is always past the second | `saver/flash.rs` | `the_limiter_decides_as_the_model_that_is_proved` |

```console
$ lean Admission.lean && lean Flash.lean          # the pinned compiler; nothing is assumed
$ lean --run Flash.lean > tables/flash.txt        # after changing a model
$ bash ../test/run.sh 5378_the_models_are_proved  # both, and that a false model is refused
```
