use crate::prelude::*;
use beet::prelude::*;

/// The params of [`SourceTalkCheck`].
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct SourceTalkCheckParams {
	/// The documents' names.
	pub documents: Vec<SmolStr>,
}

impl SourceTalkCheckParams {
	/// The phrases of a sentence about what a document's sources hold or
	/// lack, lowercase: a document says what the business is and plans, and
	/// an unknown is a todo.
	const PHRASES: [&'static str; 9] = [
		"no source",
		"the sources",
		"sources do not",
		"sources don't",
		"filed sources",
		"source filed",
		"no filed",
		"source material",
		"this sitting",
	];

	/// The verdict on `documents`.
	pub fn decide(&self, documents: &mut DocumentSet) -> CheckVerdict {
		let mut problems = Vec::new();
		let mut failing = Vec::new();
		for name in &self.documents {
			let Some(root) = documents.get(name).map(|document| document.root)
			else {
				continue;
			};
			let path = documents.path_name(name);
			let lines = documents.query(|query| query.source_talk(root));
			if !lines.is_empty() {
				problems.push(format!(
					"{path}: speaks of its sources rather than the business on line(s) {}",
					lines
						.iter()
						.map(u32::to_string)
						.collect::<Vec<_>>()
						.join(", ")
				));
				failing.push(name.clone());
			}
		}
		match problems.is_empty() {
			true => CheckVerdict::pass(format!(
				"{} documents speak of the business, never of their sources",
				self.documents.len()
			)),
			false => CheckVerdict::fail(problems.join("; "), failing),
		}
	}

	/// Whether `sentence` speaks of the document's sources: a phrase of
	/// [`Self::PHRASES`] outside a todo and a `Sources:` line.
	pub fn speaks_of_sources(sentence: &str) -> bool {
		let sentence = sentence.trim();
		if sentence.starts_with("Sources:")
			|| !Todo::find_all(sentence).is_empty()
		{
			return false;
		}
		let lower = sentence.to_lowercase();
		Self::PHRASES.iter().any(|phrase| lower.contains(phrase))
	}
}

/// `check/source-talk`: passes when no paragraph of the documents speaks of
/// what their sources hold or lack, ie "no source names the costs", which is
/// a claim with nothing behind it written as prose.
#[action]
#[derive(Default, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn SourceTalkCheck(
	params: Params<SourceTalkCheckParams>,
	cx: ActionContext<Request>,
) -> Result<Response> {
	DocumentSet::answer_check(&cx.caller, params, SourceTalkCheckParams::decide)
		.await
}

#[cfg(test)]
mod test {
	use crate::prelude::*;
	use beet::prelude::*;

	#[beet::test]
	fn finds_talk_of_sources() {
		let speaks = SourceTalkCheckParams::speaks_of_sources;
		speaks("No source filed for this sitting lists the assets.")
			.xpect_true();
		speaks("The filed sources do not give supplier prices.").xpect_true();
		speaks("We build open source tools for councils.").xpect_false();
		speaks("Sources: `assets/details.md`.").xpect_false();
		speaks("TODO(claim: no source names the insurer.)").xpect_false();
	}
}
