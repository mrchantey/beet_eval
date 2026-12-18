use crate::prelude::*;
use beet::prelude::*;

/// The params of [`AsksCheck`].
#[derive(Debug, Default, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct AsksCheckParams {}

impl AsksCheckParams {
	/// The most positions a failure lists.
	const SHOWN: usize = 6;

	/// The verdict on `documents`. An open ask is no shape failure, so the
	/// verdict lays it at no document; the triage counts asks on its own.
	pub fn decide(&self, documents: &mut DocumentSet) -> CheckVerdict {
		let asks = documents.asks();
		if asks.is_empty() {
			return CheckVerdict::pass("no open asks");
		}
		let mut positions = asks
			.iter()
			.map(|(document, ask)| {
				format!("{}:{}", documents.path_of(document), ask.line)
			})
			.collect::<Vec<_>>();
		positions.dedup();
		let more = match positions.len() > Self::SHOWN {
			true => ", ...",
			false => "",
		};
		positions.truncate(Self::SHOWN);
		let count = |kind: AskKind| {
			asks.iter().filter(|(_, ask)| ask.kind == kind).count()
		};
		CheckVerdict::fail(
			format!(
				"{} open ({} fact, {} decision, {} unsorted): {}{more}",
				asks.len(),
				count(AskKind::Fact),
				count(AskKind::Decision),
				count(AskKind::Unsorted),
				positions.join(", ")
			),
			Vec::<SmolStr>::new(),
		)
	}
}

/// `check/asks`: passes when no ask is open anywhere under the documents
/// directory, and lists where the open ones are, each kind counted apart.
#[action(route = "asks")]
#[derive(Default, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn AsksCheck(
	params: Params<AsksCheckParams>,
	cx: ActionContext<Request>,
) -> Result<Response> {
	DocumentSet::answer_check(&cx.caller, params, AsksCheckParams::decide).await
}
