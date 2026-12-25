use beet::prelude::*;

/// What a document does not know yet, written inline where it belongs as
/// `TODO(decision: ...)` or `TODO(claim: ...)`, a plain `TODO: ...` being
/// unsorted. A section with one open is graded at most 1 on every eval anchored
/// there.
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct Todo {
	/// What would close it.
	pub kind: TodoKind,
	/// The question of a decision, or the claim, as written after the colon.
	pub text: String,
	/// Its line in its file, from 1, or its paragraph's place in a file of
	/// no lines, ie a Word file.
	pub line: u32,
	/// The slug of the section it sits in, absent above the first.
	pub section: Option<SmolStr>,
}

impl Todo {
	/// The word every todo opens with, a `(` or a `:` directly after it.
	const MARKER: &str = "TODO";

	/// Every todo in one line, in order, with its kind and text. Two spellings
	/// are read: the text inside the parentheses, `TODO(decision: which market
	/// first?)`, and the text after the colon, running to the end of the line
	/// or the next todo, `TODO: the tagline`, which is what a scaffold writes.
	/// A kind the parentheses do not name, or name as neither `decision` nor
	/// `claim`, is unsorted, its text kept whole for the clerk.
	pub fn find_all(line: &str) -> Vec<(TodoKind, String)> {
		let mut todos = Vec::new();
		let mut rest = line;
		while let Some(start) = Self::position(rest) {
			let after = &rest[start + Self::MARKER.len()..];
			let (kind, text) = match after.strip_prefix('(') {
				Some(inside) => {
					let (inside, after) = Self::split_parentheses(inside);
					rest = after;
					TodoKind::split(inside)
				}
				None => {
					rest = after;
					(TodoKind::Unsorted, "")
				}
			};
			// nothing inside the parentheses, so the text follows them
			let text = match text.is_empty() {
				true => {
					let after = rest.strip_prefix(':').unwrap_or(rest);
					let end = Self::position(after).unwrap_or(after.len());
					rest = &after[end..];
					&after[..end]
				}
				false => text,
			};
			todos.push((kind, text.trim().to_string()));
		}
		todos
	}

	/// Where the first todo of `line` opens.
	fn position(line: &str) -> Option<usize> {
		line.match_indices(Self::MARKER)
			.map(|(start, _)| start)
			.find(|start| {
				line[start + Self::MARKER.len()..].starts_with(['(', ':'])
			})
	}

	/// What `inside` holds up to the parenthesis closing the one before it,
	/// and what follows that one, everything when none closes it.
	fn split_parentheses(inside: &str) -> (&str, &str) {
		let mut depth = 0;
		let close = inside.char_indices().find(|(_, char)| {
			match char {
				'(' => depth += 1,
				')' if depth == 0 => return true,
				')' => depth -= 1,
				_ => {}
			}
			false
		});
		match close {
			Some((close, _)) => (&inside[..close], &inside[close + 1..]),
			None => (inside, ""),
		}
	}
}

/// What would close a [`Todo`].
#[derive(
	Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
pub enum TodoKind {
	/// The owner's answer to a question only the owner can answer, so it
	/// carries no default and the coach challenges it instead.
	Decision,
	/// Evidence: a [`Claim`](crate::prelude::Claim) at
	/// [`Evidence::ASSERTED`](crate::prelude::Evidence::ASSERTED), true or
	/// false whatever the owner chooses, which the section rests on with
	/// nothing behind it yet. It stays in the document, and is a row of the
	/// claims register only as one of the plan's riskiest.
	Claim,
	/// The clerk's sorting: nobody has said what would close it, ie what a
	/// scaffold writes, `TODO: the tagline`, so it is sorted into a decision or
	/// a claim before anything else is written, and no decision passes for a
	/// claim unread.
	Unsorted,
}

impl TodoKind {
	/// The kind `inside`, a todo's parentheses, opens with, and the text after
	/// it: `decision: which market?`, or `decision` alone with its text
	/// elsewhere. Any other words are an unsorted todo's text.
	fn split(inside: &str) -> (Self, &str) {
		let inside = inside.trim();
		[("decision", Self::Decision), ("claim", Self::Claim)]
			.into_iter()
			.find_map(|(word, kind)| match inside.strip_prefix(word)? {
				"" => Some((kind, "")),
				after => {
					after.strip_prefix(':').map(|text| (kind, text.trim()))
				}
			})
			.unwrap_or((Self::Unsorted, inside))
	}
}

#[cfg(test)]
mod test {
	use crate::prelude::*;
	use beet::prelude::*;

	#[beet::test]
	fn finds_todos() {
		Todo::find_all("Name: TODO: the name. More text").xpect_eq(vec![(
			TodoKind::Unsorted,
			"the name. More text".to_string(),
		)]);
		Todo::find_all(
			"TODO(decision: which (first) market?) then TODO(claim: it rains) and TODO(why)",
		)
		.xpect_eq(vec![
			(TodoKind::Decision, "which (first) market?".to_string()),
			(TodoKind::Claim, "it rains".into()),
			(TodoKind::Unsorted, "why".into()),
		]);
		Todo::find_all("TODO: one. TODO(decision): two.").xpect_eq(vec![
			(TodoKind::Unsorted, "one.".to_string()),
			(TodoKind::Decision, "two.".into()),
		]);
		Todo::find_all("our TODO list, and TODOs").xpect_empty();
	}

	/// A kind that is no kind is kept whole for the clerk, never dropped or
	/// taken for the nearest one.
	#[beet::test]
	fn an_unknown_kind_is_unsorted() {
		Todo::find_all("TODO(question: who reads it?) TODO(claims: two)")
			.xpect_eq(vec![
				(TodoKind::Unsorted, "question: who reads it?".to_string()),
				(TodoKind::Unsorted, "claims: two".into()),
			]);
	}
}
