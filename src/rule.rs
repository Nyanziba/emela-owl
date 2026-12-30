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
}
