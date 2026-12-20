//! Benchmark identity is the capability's identity: every executable capability is a
//! benchmark target for each transport it is exposed on, and the only thing a declaration
//! may have to add is a representative input. That input comes from the input type
//! itself, through [`BenchmarkCases`], so that one typed case feeds the direct, MCP and
//! HTTP runners through the real serialisers, and a capability whose input type has no
//! cases does not compile.

use serde::Serialize;
use serde_json::Value;

use crate::index::Index;

/// One representative input, named so that results and baselines can refer to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedCase<T> {
    /// A short stable name: `default`, `kind-rule`, `first-object`.
    pub name: std::borrow::Cow<'static, str>,
    /// The input.
    pub input: T,
}

impl<T> NamedCase<T> {
    /// A named case.
    pub fn new(name: impl Into<std::borrow::Cow<'static, str>>, input: T) -> Self {
        NamedCase {
            name: name.into(),
            input,
        }
    }
}

/// What a case provider may look at: the repository's index, so that a case can name an
/// object that exists (`objects.get` needs a real URI) and skip itself when the
/// repository holds nothing it could ask for.
pub struct CaseContext<'a> {
    /// The index of the repository the benchmark runs against.
    pub index: &'a Index,
}

impl<'a> CaseContext<'a> {
    /// The case context of a live context: what a caller that holds a
    /// [`crate::capability::Context`] hands to a case provider.
    ///
    /// It exists so that reaching a provider does not require reaching into the index at
    /// the call site. A benchmark case is declared against the index by design — the
    /// vocabulary above says why — and a caller that only wants to *run* the declaration
    /// should not have to open the index to do it, because a page that opens the index has
    /// no way of being told apart from a page that reads it (ADR 0012).
    ///
    /// ```
    /// use majordomus_cli::capability::CaseContext;
    /// use majordomus_cli::synthetic::SyntheticRepository;
    /// let repo = SyntheticRepository::small().expect("a synthetic repository");
    /// let ctx = repo.context().expect("a context");
    /// let cases = CaseContext::of(&ctx);
    /// assert_eq!(cases.index.objects.len(), ctx.index.objects.len());
    /// ```
    pub fn of(ctx: &'a crate::capability::Context) -> Self {
        CaseContext { index: &ctx.index }
    }
}

/// Representative inputs of a capability's input type. Implemented once per input type;
/// the `capability!` macro requires it, so a new capability without a benchmark case is a
/// compile error, not a coverage report.
///
/// ```
/// use majordomus_cli::capability::{BenchmarkCases, NamedCase, CaseContext};
/// #[derive(serde::Serialize)]
/// struct Input { limit: u64 }
/// impl BenchmarkCases for Input {
///     fn benchmark_cases(_: &CaseContext<'_>) -> Vec<NamedCase<Self>> {
///         vec![NamedCase::new("default", Input { limit: 10 })]
///     }
/// }
/// ```
pub trait BenchmarkCases: Sized + Serialize {
    /// The cases, in a stable order. An empty list means "nothing to benchmark in this
    /// repository", which the coverage check reports as missing.
    fn benchmark_cases(ctx: &CaseContext<'_>) -> Vec<NamedCase<Self>>;

    /// The cases as JSON, the shape every runner serialises from.
    fn benchmark_cases_json(ctx: &CaseContext<'_>) -> Vec<NamedCase<Value>> {
        Self::benchmark_cases(ctx)
            .into_iter()
            .map(|c| NamedCase {
                name: c.name,
                input: serde_json::to_value(&c.input).unwrap_or(Value::Null),
            })
            .collect()
    }
}

/// The type-erased case provider an executable carries.
pub type CaseProvider =
    std::sync::Arc<dyn Fn(&CaseContext<'_>) -> Vec<NamedCase<Value>> + Send + Sync>;
