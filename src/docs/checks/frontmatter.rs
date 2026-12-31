use crate::prelude::*;
use beet::exports::bevy::reflect::ReflectRef;
use beet::exports::bevy::reflect::structs::Struct;
use beet::prelude::*;

/// The params of [`FrontmatterCheck`].
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct FrontmatterCheckParams {
	/// The keys each must carry, ie [`DocumentSet::META_KEYS`].
	pub keys: Vec<SmolStr>,
	/// The documents' names.
	pub documents: Vec<SmolStr>,
}

impl FrontmatterCheckParams {
	/// The verdict on `documents`.
	pub fn decide(&self, documents: &mut DocumentSet) -> CheckVerdict {
		let mut problems = Vec::new();
		let mut failing = Vec::new();
		for name in &self.documents {
			let path = documents.path_name(name);
			let document = documents.get(name).cloned();
			let meta = document.as_ref().and_then(|document| {
				documents.query(|query| query.meta(document.root).cloned())
			});
			let problem = match &document {
				None => Some(format!("{path}: missing")),
				Some(document) => match &meta {
					None => Some(match document.problems.first() {
						Some(problem) => format!("{path}: {problem}"),
						None => format!("{path}: no frontmatter"),
					}),
					Some(meta) => {
						let missing = self
							.keys
							.iter()
							.filter(|key| !Self::has_value(document, meta, key))
							.map(SmolStr::as_str)
							.collect::<Vec<_>>();
						(!missing.is_empty())
							.then(|| format!("{path}: {}", missing.join(", ")))
					}
				},
			};
			if let Some(problem) = problem {
				problems.push(problem);
				failing.push(name.clone());
			}
		}
		match problems.is_empty() {
			true => CheckVerdict::pass(format!(
				"{} on {} documents",
				self.keys.join(", "),
				self.documents.len()
			)),
			false => CheckVerdict::fail(problems.join("; "), failing),
		}
	}

	/// Whether the frontmatter gives `key` a value: an option set, a list
	/// with an item, text that is not empty. A Word file names its `authors`
	/// in its `byline`, having no paths to give, where a markdown one gives
	/// the paths.
	fn has_value(document: &DocumentFile, meta: &DocMeta, key: &str) -> bool {
		if key == "authors" && document.is_word() && meta.byline.is_some() {
			return true;
		}
		let Some(field) = Struct::field(meta, key) else {
			return false;
		};
		match field.reflect_ref() {
			ReflectRef::Enum(value) => value.variant_name() != "None",
			ReflectRef::List(list) => list.len() > 0,
			_ => field
				.try_downcast_ref::<String>()
				.is_none_or(|text| !text.is_empty()),
		}
	}
}

/// `check/frontmatter`: passes when every document resolves and its
/// frontmatter carries every key with a value.
#[action]
#[derive(Default, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn FrontmatterCheck(
	params: Params<FrontmatterCheckParams>,
	cx: ActionContext<Request>,
) -> Result<Response> {
	DocumentSet::answer_check(
		&cx.caller,
		params,
		FrontmatterCheckParams::decide,
	)
	.await
}

#[cfg(test)]
mod test {
	use super::*;

	fn authors_of(file: &str, bytes: MediaBytes) -> CheckVerdict {
		let mut documents =
			DocumentSet::from_sources(fwd_path!("docs"), vec![(
				FwdPath::new(file).unwrap(),
				bytes,
			)])
			.unwrap();
		FrontmatterCheckParams {
			keys: vec!["authors".into()],
			documents: vec!["brand".into()],
		}
		.decide(&mut documents)
	}

	/// A Word file has no paths to give, so its byline names its authors. A
	/// markdown file's byline is no path to an actor.
	#[beet::test]
	fn a_byline_names_the_authors_of_a_word_file_alone() {
		authors_of(
			"brand.docx",
			WordFixture::new("<w:p><w:r><w:t>Stalls.</w:t></w:r></w:p>")
				.with_properties("<dc:creator>Ada Lovelace</dc:creator>")
				.bytes(),
		)
		.pass
		.xpect_true();
		let markdown = authors_of(
			"brand.md",
			MediaBytes::new_markdown(
				"---\nbyline: Ada Lovelace\n---\n\n# Brand\n",
			),
		);
		markdown.pass.xpect_false();
		markdown.detail.xpect_contains("docs/brand: authors");
	}
}
