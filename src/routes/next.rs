use super::*;
use crate::prelude::*;
use beet::prelude::*;

/// `eval/next`: the next unit of work and why, with the document and rubric
/// tables the choice was made from, computed from the same run as
/// `eval/results`: the [`NextReport`] for a markup `Accept` and the stored
/// [`NextStep`] for a serde one.
#[action(route = "next")]
#[derive(Default, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn EvalNext(
	cx: ActionContext<Request>,
) -> Result<DataPage<NextStep>> {
	let step = NextStep::of(&cx.caller).await?;
	DataPage::new(&cx.caller, rsx! { <NextReport step=step.clone()/> }, step)
		.await
}

impl NextStep {
	/// The next unit of work in the workspace `caller` resolves, from one run
	/// over it and how far each form has come.
	pub async fn of(caller: &AsyncEntity) -> Result<Self> {
		let mut run = Run::of(caller).await?;
		let mut forms = Vec::new();
		for (reference, _) in run.workspace.rubrics() {
			let stage = FormStage::of(&run.workspace, &reference).await?;
			forms.push((reference, stage));
		}
		Self::compute(
			&run.workspace,
			&mut run.documents,
			&run.verdicts,
			&run.results,
			&forms,
		)
	}
}

#[cfg(test)]
mod test {
	use crate::prelude::*;
	use beet::prelude::*;

	#[beet::test]
	async fn names_the_next_unit_of_work() {
		let mut fixture = Fixture::new().await;
		fixture
			.ok("eval/next")
			.await
			.xpect_starts_with(
				"## Next: write product\n\ndocs/product holds 1 decision ask(s) in sections no claim names: add each section to the claim it rests on with `eval/put`, or raise a claim when none does.\n",
			)
			.xpect_contains(
				"| product | yes | 1 | 0/1/1 | 0 | 11 | 4 | 0/4 | 2026-10-04 |",
			);
		let step = MediaType::Json
			.deserialize::<NextStep>(
				fixture
					.ok("eval/next --accept=application/json")
					.await
					.as_bytes(),
			)
			.unwrap();
		step.verb.xpect_eq(NextVerb::Write);
		step.targets.xpect_eq(vec![SmolStr::new("product")]);
	}

	/// Shape before substance: a document failing a shape check is written
	/// before the one with the widest gap, and before anything is graded.
	#[beet::test]
	async fn shape_comes_before_substance() {
		let mut fixture = Fixture::new().await;
		let brand = fixture.read("docs/brand.md").await;
		fixture
			.store
			.insert(
				&fwd_path!("docs/brand.md"),
				brand.replace("## Voice", "## Tone"),
			)
			.await
			.unwrap();
		fixture
			.ok("eval/next")
			.await
			.xpect_starts_with("## Next: write brand")
			.xpect_contains("Shape before substance.");
	}

	/// An unsorted ask, as a scaffold writes it, is sorted once every sorted
	/// decision is claimed: a decision left unsorted never reaches the coach.
	#[beet::test]
	async fn unsorted_asks_are_sorted_after_claims() {
		let mut fixture = Fixture::new().await;
		fixture.ok("eval/next").await.xpect_contains(
			"holds 1 decision ask(s) in sections no claim names",
		);
		let product = fixture.read("docs/product.md").await;
		fixture
			.store
			.insert(
				&fwd_path!("docs/product.md"),
				product.replace("TODO(ask decision:", "TODO(ask fact:"),
			)
			.await
			.unwrap();
		let brand = fixture.read("docs/brand.md").await;
		fixture
			.store
			.insert(
				&fwd_path!("docs/brand.md"),
				brand.replace(
					"TODO(ask fact: how plain or playful the voice is.)",
					"TODO(ask): how plain or playful the voice is.",
				),
			)
			.await
			.unwrap();
		fixture
			.ok("eval/next")
			.await
			.xpect_starts_with(
				"## Next: write brand\n\ndocs/brand holds 1 unsorted ask(s)",
			)
			.xpect_contains("| brand | yes | 1 | 1/0/0 |");
	}

	/// A decision in a document's lead is its summary, resting on its
	/// sections' claims, so it is never sent to be claimed.
	#[beet::test]
	async fn a_lead_decision_needs_no_claim() {
		let mut fixture = Fixture::new().await;
		let product = fixture.read("docs/product.md").await;
		fixture
			.store
			.insert(
				&fwd_path!("docs/product.md"),
				product.replace("TODO(ask decision:", "TODO(ask fact:"),
			)
			.await
			.unwrap();
		let brand = fixture.read("docs/brand.md").await;
		fixture
			.store
			.insert(
				&fwd_path!("docs/brand.md"),
				brand.replace(
					"The name is Acme Stalls,",
					"TODO(ask decision: the conclusions.) The name is Acme Stalls,",
				),
			)
			.await
			.unwrap();
		fixture
			.ok("eval/next")
			.await
			.xnot()
			.xpect_contains("no claim names")
			.xpect_contains("| brand | yes | 2 | 0/1/0 |");
	}
}
