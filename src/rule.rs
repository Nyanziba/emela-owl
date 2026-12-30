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
    pub requires_config: bool,
    pub requires_project: bool,
    pub requires_audit: bool,
    pub name: &'static str,
    pub level: Level,
    pub message: &'static str,
    pub hint: &'static str,
}

macro_rules! catalogue {
    ($($id:ident, $level:ident, $name:literal, $message:literal, $hint:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
        pub enum Rule { $($id,)* }

        impl Rule {
            pub const ALL: &[Self] = &[$(Rule::$id,)*];

            pub fn describe(self) -> Description {
                match self {
                    $(Rule::$id => Description {
                        id: stringify!($id), name: $name, level: Level::$level,
                        requires_diff: self.requires_diff(),
                        requires_config: self.config_key().is_some(),
                        requires_project: self.requires_project(),
                        requires_audit: self.is_audit(),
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
    pub fn is_audit(self) -> bool {
        matches!(self, Self::EL701 | Self::EL702 | Self::EL703 | Self::EL704)
    }
    pub fn can_baseline(self) -> bool {
        !self.requires_diff() && !self.is_audit()
    }
    pub fn requires_diff(self) -> bool {
        matches!(
            self,
            Self::EL501
                | Self::EL502
                | Self::EL503
                | Self::EL504
                | Self::EL505
                | Self::EL506
                | Self::EL507
                | Self::EL508
                | Self::EL509
                | Self::EL510
                | Self::EL511
                | Self::EL512
                | Self::EL513
                | Self::EL514
                | Self::EL515
                | Self::EL516
                | Self::EL517
                | Self::EL518
        )
    }
    pub fn requires_project(self) -> bool {
        matches!(self, Self::EL513 | Self::EL518 | Self::EL655)
    }
    pub fn config_key(self) -> Option<&'static str> {
        Some(match self {
            Self::EL514 => "allowed_paths",
            Self::EL651 => "deny_imports",
            Self::EL652 => "max_module_functions",
            Self::EL653 => "max_coupling",
            Self::EL654 => "max_public_functions",
            Self::EL658 => "forbid_calls",
            _ => return None,
        })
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

    EL508, Review, "lost-test-subject",
    "A test still asserts something but no longer reaches a previously exercised function.",
    "Check the original behavior through a replacement test or restore the call.";

    EL509, Review, "removed-input-guard",
    "A parameter guard that rejected input disappeared.",
    "Confirm the validation moved to a reliable boundary and keep a rejection test.";

    EL510, Review, "new-error-default",
    "A specific failure now becomes a fixed result.",
    "Verify the fallback cannot be confused with normal success.";

    EL511, Review, "logic-replaced-by-constant",
    "A parameter-dependent body now returns a fixed value.",
    "Verify behavior across different inputs and restore the missing computation.";

    EL512, Review, "untested-branch-change",
    "Control flow grew without a corresponding change in the tests reaching it.",
    "Check an input taking the new path. Static reachability does not measure coverage.";

    EL513, Review, "dependency-growth",
    "The manifest adds several direct dependencies.",
    "Review new imports and keep only required direct dependencies.";

    EL514, Review, "outside-change-scope",
    "A project file outside the configured change scope differs from the merge base.",
    "Confirm this file belongs to the intended change.";

    EL515, Review, "reduced-lint-coverage",
    "The project lint configuration excludes checks that previously ran or relaxes a policy.",
    "Record the justification and keep the intended CI checks enabled.";

    EL516, Review, "removed-public-api",
    "A previously exported declaration or part of its public interface is no longer available.",
    "Restore the previous name or member, or document the migration and check external consumers.";

    EL517, Review, "changed-api-contract",
    "A public contract changed in a way that may require clients to adapt.",
    "Check named calls, types, effects and exhaustive matches. Keep a compatible entry point when needed.";

    EL518, Review, "previous-client-error",
    "An old client produced a compiler error at a reference to a changed public API.",
    "Check the old reference and diagnostic code. Consider a compatibility shim or document how to migrate.";

    EL601, Review, "detached-test-result",
    "A test discards a computed result and checks a separate value.",
    "Check the returned result against an independent expected value.";

    EL602, Review, "copied-expectation",
    "This expectation reproduces the subject’s computation with its actual arguments.",
    "Use a known example or an independent property that can catch a faulty formula.";

    EL603, Review, "tautological-check",
    "The assertion condition is true whenever it finishes evaluating.",
    "Remove the unconditional alternative and test a result that can differ.";

    EL604, Review, "indistinguishable-failure",
    "The asserted fallback also matches a possible or independently expected successful value.",
    "Check which outcome occurred before comparing the value.";

    EL605, Review, "repeated-verification",
    "This test repeats an equivalent assertion on the same immutable value.",
    "Check whether a second input or result was intended.";

    EL606, Review, "unobserved-through-helper",
    "The value passed to a test helper does not reach its checks.",
    "Verify the supplied value in the helper or check it directly.";

    EL607, Review, "unreachable-verification",
    "The test cannot reach this verification on the indicated path.",
    "Check the guard and put the assertion on a path that can run.";

    EL611, Review, "always-true-condition",
    "This integer or boolean expression covers the entire domain.",
    "Check the range endpoints and whether both conditions should be required.";

    EL612, Review, "contradictory-condition",
    "No value can satisfy these conditions together.",
    "Check the comparison direction, endpoints and boolean operator.";

    EL613, Review, "covered-branch",
    "An earlier branch already accepts every value this condition can accept.",
    "Put the more specific case first or change the overlap.";

    EL614, Review, "duplicate-predicate",
    "The same comparison occurs twice with unchanged operands.",
    "Check for a missing second comparison before removing the duplicate.";

    EL615, Review, "zero-divisor",
    "This integer divisor is zero on the indicated path.",
    "Handle zero before integer division or remainder to avoid a defect.";

    EL616, Review, "index-outside-collection",
    "The index falls outside the known collection bounds.",
    "Check the zero-based index and the behavior of this operation.";

    EL617, Review, "integer-wrap",
    "This operation wraps at the inferred integer width.",
    "Confirm wraparound is intended or use checked arithmetic.";

    EL618, Review, "unchanged-recursion",
    "A direct recursive call repeats the same arguments without changing state.",
    "Check that the next step moves toward the base case.";

    EL619, Review, "redundant-boolean",
    "This expression returns the original boolean unchanged.",
    "Use the original condition when the branches add no behavior.";

    EL621, Review, "misplaced-argument",
    "These positional arguments do not match the corresponding parameter names.",
    "Check parameter order and consider named arguments.";

    EL622, Review, "unused-input",
    "This function uses some of its named inputs but ignores another.",
    "Verify the calculation or mark a deliberately unused parameter with an underscore.";

    EL623, Review, "example-specific-result",
    "Literal input overrides reproduce the tested examples before a general calculation.",
    "Check an unlisted input and replace special cases only if the formula should apply.";

    EL624, Review, "discarded-transform",
    "A transformation is discarded and the original input is returned.",
    "Check whether the transformed value should be returned.";

    EL625, Review, "conflicting-order-doc",
    "A documented sort order contradicts the returned ordering operation.",
    "Verify the ordering contract and correct either the implementation or the documentation.";

    EL626, Review, "success-on-failure",
    "A failure branch returns the same success marker as the normal path.",
    "Distinguish successful and failed outcomes or document intentional recovery.";

    EL627, Review, "redundant-adapters",
    "A private single-use adapter chain only packages and immediately unpacks the same value.",
    "Consider passing the value directly when no boundary needs the adapter.";

    EL628, Review, "inconsistent-sibling",
    "Similar calculations use different parameter positions in one repeated operation.",
    "Compare the sibling expressions for an incomplete copy or an intentional exception.";

    EL631, Review, "overwritten-field",
    "An update is immediately superseded before the changed field is used.",
    "Check the later field name and preserve any required evaluation.";

    EL632, Review, "unused-computation",
    "The result of an effect-free calculation is not used.",
    "Check whether the value should contribute to the return value. Preserve required failures.";

    EL633, Review, "mismatched-validation",
    "The value used in a guarded operation differs from the value tested.",
    "Check the actual operand at the point of use.";

    EL634, Review, "lost-failure-detail",
    "Distinct failures are mapped to the same error without retaining the cause.",
    "Preserve the original cause or document the intentionally narrower interface.";

    EL635, Review, "conversion-chain",
    "Several lossless conversions return to the original representation.",
    "Check whether the intermediate representations serve any purpose.";

    EL636, Review, "restored-state",
    "A saved state is restored before the intervening write is read.",
    "Check the state being restored and the missing use.";

    EL641, Review, "unobserved-state-write",
    "A local state write is overwritten or discarded before any read.",
    "Check whether a consumer or the final state is missing.";

    EL642, Review, "partial-task-join",
    "A task is joined only on some normal paths.",
    "Check whether the task should complete before the group ends and interrupts unjoined work.";

    EL643, Review, "partial-release",
    "A handler releases its acquired resource on only some normal paths.",
    "Check ownership and release the handle on all required paths.";

    EL644, Review, "duplicate-release",
    "The same acquired field is released twice along a path.",
    "Confirm ownership and release each handle once.";

    EL645, Review, "propagated-effect",
    "A callee appears to be the only reason this effect propagates, yet its body does not require it.",
    "Review both signatures together before narrowing the effect.";

    EL646, Review, "deeply-nested-handlers",
    "Several handler scopes are nested in one expression.",
    "Check whether lifetimes require the nesting before simplifying.";

    EL647, Review, "collapsed-errors",
    "Different error constructors explicitly return the same fallback.",
    "Check that callers do not need to distinguish the failures.";

    EL648, Review, "pure-body",
    "A public effectful signature has a body with no inferred effect or failure.",
    "Verify the public contract before narrowing it.";

    EL649, Review, "interrupted-cleanup",
    "A direct resource acquisition is followed by a fallible step before cleanup.",
    "Make cleanup run on failure as well as success, for example in a handler.";

    EL651, Review, "forbidden-import",
    "An import crosses a configured module boundary.",
    "Follow the project’s dependency direction or update the rule with justification.";

    EL652, Review, "large-module",
    "This module exceeds the configured size threshold.",
    "Look for cohesive groups of declarations that could be separated.";

    EL653, Review, "coupled-function",
    "A single function reaches many different modules.",
    "Review the distinct responsibilities and delegated operations.";

    EL654, Review, "broad-public-surface",
    "A module exposes many functions used only inside the same project module.",
    "Verify external API obligations before reducing visibility.";

    EL655, Review, "unused-dependency",
    "No compiled project module imports this direct dependency.",
    "Check target-specific code and other consumers before changing the manifest.";

    EL656, Review, "matching-record-shape",
    "Another module declares an equivalent record layout.",
    "Check whether these types represent the same concept or deliberately distinct roles.";

    EL657, Review, "standard-combinator",
    "This combination has a direct standard library operation.",
    "Check order, evaluation and allocation before replacing the combination.";

    EL658, Review, "forbidden-call",
    "A resolved call conflicts with a configured project rule.",
    "Use the approved abstraction or document an exception.";

    EL701, Review, "unjustified-suppression",
    "An exclusion has no matching justification or expiry.",
    "Restore the check or record a specific reason, scope and expiry in [[exception]].";

    EL702, Review, "expired-suppression",
    "An exclusion is past its last approved UTC date.",
    "Remove the exclusion and review the underlying finding before extending it.";

    EL703, Review, "excess-suppression",
    "More findings were hidden than the declared limit.",
    "Examine the additional occurrences. Avoid increasing the approved count automatically.";

    EL704, Review, "unused-suppression",
    "An exclusion no longer has a matching finding in the inspected scope.",
    "Remove the obsolete exception or unused --ignore argument.";
}
