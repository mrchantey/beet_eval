//! The coach's material and its sitting: the workspace suite's claims
//! register, the claims the subject's plan rests on with how far each has been
//! tested on the [`Evidence`] ladder, and the document suite's coach
//! actions, the moves a sitting makes against them.
//!
//! A sitting is a conversation with the owner, a held thread entered by its
//! url, `coach/<claim id>`: a workspace's `coach.bsx` serves the url as a page
//! each surface builds its own of, whose window joins the claim's thread, and
//! the route holds the sitting's behavior, `templates/CoachSitting.bsx`,
//! started when the first person opens the url and stopped a linger after
//! the last leaves. So it is never a unit the loop runs, and two people on one
//! claim sit in one sitting.
//! It holds the claim [`Claim::pick`] picks, the highest stakes, then the
//! least evidence, then an open one, which `eval/next` names when it is
//! fatal at evidence 0 or 1, [`HoldClaim`] reading it off the entry. The
//! coach asks one question per turn, gives a decision no default, keeps the
//! register through `eval/put`, and ends with one assignment written to the
//! claim's test, which [`AssignmentWritten`] sees and ends the sitting on.
//! A sitting is typed or spoken, its page's voice bar or the url's `voice`
//! param turning voice on, and `coach/<claim id>/call` holds it as a call,
//! both speaking at once, which [`AssignmentGiven`] ends once the
//! assignment is written and said.
mod assignment_written;
mod claim;
mod coach_action;
#[cfg(all(test, feature = "rig"))]
mod sitting_rig;
pub use assignment_written::*;
pub use claim::*;
pub use coach_action::*;
