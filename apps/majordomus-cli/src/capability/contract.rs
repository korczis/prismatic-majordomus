//! Contracts: the shapes a host in this crate calls scripted capabilities by.
//!
//! A surface that wants to be extended declares one [`Contract`] beside itself — the function a
//! member defines, what it is given, what it must answer and within what bounds — and lists it in
//! [`all`]. A definition under `capabilities/` that says `implements: <id>` is then a member:
//! validated, tested, benchmarked and documented from the declaration, and reached through the
//! host's own capability. Nothing about a member is written anywhere else.

use serde_json::Value;

use super::schema::CanonicalSchema;
use crate::script::Limits;

/// One extension point.
pub(crate) struct Contract {
    /// `<surface>.<thing>/v<n>`; a change a member would notice is another version.
    pub(crate) id: &'static str,
    /// What a member is, in a sentence.
    pub(crate) about: &'static str,
    /// The namespace of every member's id.
    pub(crate) namespace: &'static str,
    /// The capability that runs the members.
    pub(crate) host: &'static str,
    /// The function a member defines.
    pub(crate) entry: &'static str,
    /// What the function is given, in order: a name and a shape.
    pub(crate) arguments: fn() -> Vec<(&'static str, CanonicalSchema)>,
    /// What it answers with.
    pub(crate) output: fn() -> CanonicalSchema,
    /// The words a member's description may ask its host to fill in, in braces.
    pub(crate) words: &'static [&'static str],
    /// The work one call may do.
    pub(crate) limits: Limits,
    /// Named argument lists every member is tested and benchmarked with.
    pub(crate) fixtures: fn() -> Vec<(&'static str, Vec<Value>)>,
}

/// Every contract of this crate.
pub(crate) fn all() -> Vec<Contract> {
    vec![crate::saver::scene::contract()]
}

/// The contract a definition names, or a refusal that names the ones there are.
pub(crate) fn find(id: &str) -> Result<Contract, String> {
    let mut known = Vec::new();
    for c in all() {
        if c.id == id {
            return Ok(c);
        }
        known.push(c.id);
    }
    Err(format!(
        "implements: no contract {id:?}; there is {}",
        known.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_contract_is_versioned_bounded_and_has_a_fixture_of_its_own_shape() {
        for c in all() {
            assert!(c.id.contains("/v"), "{}", c.id);
            assert!(c.limits.operations > 0, "{}: unbounded", c.id);
            let arguments = (c.arguments)();
            let fixtures = (c.fixtures)();
            assert!(
                !fixtures.is_empty(),
                "{}: nothing to test a member with",
                c.id
            );
            for (name, values) in fixtures {
                assert_eq!(values.len(), arguments.len(), "{} {name}", c.id);
                for ((argument, schema), value) in arguments.iter().zip(&values) {
                    let v = jsonschema::validator_for(&schema.schema).expect("a schema");
                    if let Err(e) = v.validate(value) {
                        panic!("{} {name} {argument}: {e}", c.id);
                    }
                }
            }
        }
    }

    #[test]
    fn an_unknown_contract_is_refused_naming_the_known_ones() {
        let e = find("saver.scene/v0").err().expect("refused");
        assert!(e.contains("saver.scene/v1"), "{e}");
    }
}
