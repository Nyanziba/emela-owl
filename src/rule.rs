//! Stable rule identifiers shared by selection, reports, and the catalogue.
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Warning,
    Review,
    Error,
}

#[derive(Debug, Serialize)]
pub struct Description {
    pub id: &'static str,
    pub requires_diff: bool,
    pub name: &'static str,
    pub level: Level,
    pub message: &'static str,
    pub hint: &'static str,
}

macro_rules! catalogue {
    ($($id:ident, $level:ident, $name:literal, $message:literal, $hint:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
        pub enum Rule { $($id,)* }

        impl Rule {
            pub const ALL: &[Self] = &[$(Rule::$id,)*];

            pub fn describe(self) -> Description {
                match self {
                    $(Rule::$id => Description {
                        id: stringify!($id), name: $name, level: Level::$level,
                        requires_diff: self.requires_diff(),
                        message: $message, hint: $hint,
                    },)*
                }
            }
        }

        impl std::str::FromStr for Rule {
            type Err = String;
            fn from_str(value: &str) -> Result<Self, String> {
                match value {
                    $(stringify!($id) => Ok(Rule::$id),)*
                    _ => Err(format!("unknown rule {value:?}. See --list-rules")),
                }
            }
        }
    }
}

impl Rule {
    pub fn requires_diff(self) -> bool {
        self >= Rule::EL501
    }
}

catalogue! {
    EL001, Warning, "unfinished-todo",
    "This call to the Prelude's todo() raises a defect when reached.",
    "Implement the missing path and add a test for the intended result or failure.";

    EL002, Warning, "vacuous-assertion",
    "This assertion checks a condition that is always true.",
    "Exercise the behavior and compare the observed result with an independent expectation.";

    EL003, Warning, "empty-test",
    "This test has an empty body or evaluates only unit.",
    "Exercise the subject with a concrete input and check an observable result or expected failure.";

    EL004, Warning, "unchecked-test-result",
    "The test returns Bool. Returning False normally still counts as a pass.",
    "If the result decides success, assert the intended condition. Check that a wrong result fails the test.";

    EL005, Warning, "identical-branches",
    "The then and else blocks have the same syntax.",
    "Check both outcomes against the requirement. Preserve evaluation of the condition if it can fail or have effects.";

    EL006, Warning, "test-skips-assertion",
    "A failure can skip this test's assertion and the wildcard arm returns unit.",
    "Let unexpected errors fail the test. Match an expected error explicitly and check its contents.";

    EL101, Review, "discarded-failure",
    "This wildcard escape arm discards the error and returns unit.",
    "Check whether best-effort handling is intended. Otherwise propagate the error or handle the expected case explicitly.";

    EL102, Review, "placeholder-panic",
    "The Prelude panic message describes unfinished work.",
    "Verify the path is implemented. If it is unreachable, identify the invariant that rules it out.";

    EL103, Review, "duplicate-implementation",
    "This implementation matches another function after renaming its parameters and locals.",
    "Compare both contracts and their tests. Share the implementation only if they should change together.";

    EL104, Review, "forwarding-wrapper",
    "This private function only forwards its parameters in order to another project function.",
    "Check whether the name or boundary adds a contract. If it does not, consider calling the delegate directly.";

    EL105, Review, "inert-test-body",
    "This test only declares or builds values. It performs no check or call.",
    "Run the operation and check an observable outcome. Call any validation helper you meant to execute.";

    EL106, Review, "identical-match-results",
    "All unguarded match arms return the same simple value.",
    "Check the intended result for each pattern. Preserve evaluation of the matched expression if it can fail or have effects.";

    EL201, Review, "constant-for-all-inputs",
    "This function ignores its named parameters and returns a fixed value.",
    "Check that the result need not depend on the inputs. Test two inputs with different expected results.";

    EL202, Review, "test-specific-cases",
    "At least two literal cases mirror test examples and other inputs reach a placeholder.",
    "Check the general rule with inputs outside the examples. Keep a lookup table if the specification defines one.";

    EL203, Review, "library-equivalent",
    "This function implements an operation already available in the Emela libraries.",
    "Compare the edge cases and public contract before using the library operation.";

    EL204, Review, "repeated-statements",
    "A sequence of statements also occurs in a different function.",
    "Check whether the repeated steps should evolve together. Keep independent implementations separate.";

    EL205, Review, "forwarding-chain",
    "Several private functions in a row only forward the same arguments.",
    "Check the contract of each layer and keep any boundary needed by callers.";

    EL206, Review, "single-specialization",
    "All observed calls to this private generic function use one concrete type.",
    "Check whether more types are planned and whether the abstraction simplifies the callers.";

    EL207, Review, "immediate-return-binding",
    "The last unannotated binding is immediately returned without any other use.",
    "Consider returning the expression directly if the name adds no information.";

    EL208, Review, "contradictory-return-doc",
    "A literal return documented for this function disagrees with its constant body.",
    "Check the requirement and update either the implementation and its tests or the stale documentation.";

    EL211, Review, "same-call-oracle",
    "Both sides of this assertion use the same computation on the same inputs.",
    "Choose an independent expected value or check a property derived from the specification.";

    EL212, Review, "duplicate-test",
    "Another test already performs the same checks with the same inputs.",
    "Check the scenarios. If they are meant to be distinct, vary the inputs or assertions.";

    EL213, Review, "unexamined-failure",
    "Direct tests exercise successful results but no handling of the declared failure was found.",
    "Check the failure contract with an invalid input and match the specific expected error.";

    EL214, Review, "untested-boundary",
    "Direct examples exercise both sides of this integer threshold but omit equality.",
    "Check the exact threshold as well as its neighbours. Other tests may cover it indirectly.";

    EL215, Review, "unchecked-test-path",
    "A normal path through this test can finish without reaching a check.",
    "Verify the result on every intended path, including the case where the condition is false.";

    EL216, Review, "unchecked-test-helper",
    "This test delegates to a helper without checking its result or reaching an assertion.",
    "Inspect the helper chain. Assert its result or have the helper check the relevant outcome.";

    EL217, Review, "aliased-expectation",
    "The expected and actual values refer to the same value through local bindings.",
    "Obtain the expectation independently. Changing a binding name does not create a new value.";

    EL301, Review, "collapsed-errors",
    "A wildcard converts several possible errors into a single constant fallback.",
    "Handle expected errors by name and check whether unexpected errors should propagate.";

    EL302, Review, "unused-effect-requirement",
    "A private function requests a concrete effect not required by its body.",
    "Check the intended interface and downstream callers before narrowing the uses clause.";

    EL303, Review, "unused-handler",
    "A named handler capability is never used and has no visible initialization or release work.",
    "Check for an intentional scope or lifetime before removing this handler.";

    EL304, Review, "read-only-state",
    "The state opened here is only read directly.",
    "Check whether an immutable binding would express the same lifetime and result.";

    EL305, Review, "discarded-task",
    "The task handle is discarded directly before its group can exit.",
    "Check whether the task should run to completion. Join it or arrange explicit synchronization.";

    EL306, Review, "missing-handler-release",
    "This handler stores an acquired resource and has no release despite a matching cleanup function.",
    "Check ownership. If the handler owns the resource, clean it up in release on both success and failure.";

    EL307, Review, "coupled-type-parameters",
    "Two type parameters vary together at every observed call to this private function.",
    "Consider whether one type parameter expresses the intended relationship. Preserve independent types when needed.";

    EL308, Review, "unused-trait-bound",
    "A private generic function forwards a value unchanged without using its declared trait constraint.",
    "Check whether callers rely on the constraint before removing it.";

    EL309, Review, "redundant-option",
    "This expression constructs and immediately inspects an Option or returns it unchanged.",
    "Use the original value if the intermediate Option adds no behavior. Preserve evaluation order.";

    EL401, Review, "loop-collection",
    "An invariant collection is built inside a loop.",
    "Measure allocations for this target and consider sharing the collection if evaluation can safely move.";

    EL402, Review, "repeated-computation",
    "A computation is repeated on the same inputs in straight-line code.",
    "Measure the cost and consider binding the first result if sharing is safe.";

    EL403, Review, "loop-invariant-call",
    "This call uses invariant inputs on every iteration.",
    "Measure the cost. Preserve when the call runs, including empty loops, defects and termination.";

    EL404, Review, "collection-round-trip",
    "Two inverse collection conversions run without intervening work.",
    "Check value semantics and whether the original collection can be used directly.";

    EL405, Review, "growing-string",
    "A loop passes an extended string back into its accumulator.",
    "Measure copying on large inputs. Consider collecting pieces and joining once.";

    EL406, Review, "nested-traversal",
    "Nested iterations may repeat a traversal for every element.",
    "Check bounds and measure representative inputs before changing the algorithm.";

    EL407, Review, "complex-control-flow",
    "This function contains many independent decisions or deeply nested control flow.",
    "Review the paths and their tests. Extract a named operation only where it clarifies the contract.";

    EL501, Review, "weakened-check",
    "A check became less restrictive or conditional compared to the baseline.",
    "Confirm the changed contract with an example that used to fail this check.";

    EL502, Review, "removed-verification",
    "A test or an assertion present in the baseline is missing.",
    "Find the replacement coverage or restore the check. Test the behavior that would regress.";

    EL503, Review, "new-error-suppression",
    "A new wildcard error handler discards the failure or substitutes a constant.",
    "Confirm which failures can be safely ignored and keep unexpected ones visible.";

    EL504, Review, "changed-expectation",
    "A literal expectation changed while the checked call and its inputs stayed the same.",
    "Verify the new expectation against the requirement independently of the implementation.";

    EL505, Review, "new-unreachable-function",
    "No path from project entry points or tests to this new private function was found.",
    "Check whether a call was omitted or an obsolete helper was introduced.";

    EL506, Review, "increased-complexity",
    "The decision count of this function increased substantially.",
    "Review the newly introduced paths and verify their boundary cases.";

    EL507, Review, "public-api-change",
    "A public declaration was removed or its interface changed.",
    "Check downstream consumers, including named arguments and inferred return types.";
}
