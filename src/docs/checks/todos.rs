use crate::prelude::*;
use beet::prelude::*;

/// The params of [`TodosCheck`].
#[derive(Debug, Default, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct TodosCheckParams {}

impl TodosCheckParams {
	/// The most positions a failure lists.
	const SHOWN: usize = 6;

	/// The verdict on `documents`. An open todo is no shape failure, so the
	/// verdict lays it at no document; the triage counts todos on its own.
	pub fn decide(&self, documents: &mut DocumentSet) -> CheckVerdict {
		let todos = documents.todos();
		if todos.is_empty() {
			return CheckVerdict::pass("no open todos");
		}
		let mut positions = todos
			.iter()
			.map(|(document, todo)| {
				format!("{}:{}", documents.path_of(document), todo.line)
			})
			.collect::<Vec<_>>();
		positions.dedup();
		let more = match positions.len() > Self::SHOWN {
			true => ", ...",
			false => "",
		};
		positions.truncate(Self::SHOWN);
		let count = |kind: TodoKind| {
			todos.iter().filter(|(_, todo)| todo.kind == kind).count()
		};
		CheckVerdict::fail(
			format!(
				"{} open ({} decision, {} claim, {} unsorted): {}{more}",
				todos.len(),
				count(TodoKind::Decision),
				count(TodoKind::Claim),
				count(TodoKind::Unsorted),
				positions.join(", ")
			),
			Vec::<SmolStr>::new(),
		)
	}
}

/// `check/todos`: passes when no todo is open anywhere under the documents
/// directory, and lists where the open ones are, each kind counted apart.
#[action]
#[derive(Default, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn TodosCheck(
	params: Params<TodosCheckParams>,
	cx: ActionContext<Request>,
) -> Result<Response> {
	DocumentSet::answer_check(&cx.caller, params, TodosCheckParams::decide)
		.await
}
