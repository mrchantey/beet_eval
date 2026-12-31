use super::*;
use crate::prelude::*;
use beet::prelude::*;

/// `eval/new <name> <author>`: lays out the documents directory from the
/// outline, one file per document with its frontmatter, title and every
/// section, an empty data block under each section that owns one, a tagline
/// line where a check asks for one, and a todo in every body, so `check/todos`
/// fails until the clerk has been through. Every document credits `author` by
/// the path of their own, `actors/<author>.md`, written where there is none.
/// Refuses a directory that is not empty.
#[action]
#[derive(Default, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn EvalNew(
	/// The subject's name, the index's title.
	#[param(path)]
	name: SmolStr,
	/// The name of whoever writes the documents, ie `Ada Lovelace`.
	#[param(path)]
	author: SmolStr,
	cx: ActionContext<Request>,
) -> Result<Response> {
	let workspace = LoadedWorkspace::of(&cx.caller).await?;
	workspace.require_clean()?;
	let docs = workspace.docs();
	if docs.store_exists().await.unwrap_or(false)
		&& !docs.list().await?.is_empty()
	{
		return refusal(format!(
			"{}/ is not empty; refusing to scaffold over it\n",
			workspace.manifest.docs
		))
		.xok();
	}
	let outline = workspace.outline()?;
	let taglined = workspace
		.evals
		.iter()
		.filter_map(|suite_eval| suite_eval.eval.levels.check())
		.filter(|check| check.route.as_str() == "tagline")
		.filter_map(|check| {
			check.params.clone().into_serde::<TaglineCheckParams>().ok()
		})
		.map(|params| params.document)
		.collect::<Vec<_>>();
	let today = Date::today();
	let mut written = String::new();
	// who the documents credit, a document of the workspace's own
	let actor = FwdPath::new(format!("actors/{}.md", Address::slug(&author)))?;
	if !workspace.store.exists(&actor).await? {
		let described = (
			DocMeta {
				title: Some(author.to_string()),
				..default()
			},
			Actor::PERSON,
		);
		workspace
			.store
			.insert(
				&actor,
				markdown_of(&cx.caller, described, Some(MediaType::Toml))
					.await?,
			)
			.await?;
		written.push_str(&format!("{actor}\n"));
	}
	for spec in &outline.documents {
		let title = match spec.name.as_str() {
			"index" => name.to_string(),
			name => {
				let mut chars = name.chars();
				chars
					.next()
					.map(|first| first.to_uppercase().chain(chars).collect())
					.unwrap_or_default()
			}
		};
		let sections = spec
			.sections
			.iter()
			.map(|section| {
				let address = format!(
					"{}#{}",
					spec.name,
					Address::slug(&section.heading)
				);
				ScaffoldSection {
					heading: section.heading.clone(),
					blocks: outline
						.blocks
						.iter()
						.filter(|block| block.lives_in.as_str() == address)
						.map(|block| ScaffoldBlock {
							name: block.name.clone(),
							header: block
								.columns
								.iter()
								.map(|column| column.name.as_str())
								.collect::<Vec<_>>()
								.join(","),
						})
						.collect(),
				}
			})
			.collect::<Vec<_>>();
		// the document's metadata leads its render as its frontmatter
		let meta = DocMeta {
			created: Some(today.into()),
			updated: Some(today.into()),
			authors: vec![actor.clone().into()],
			..default()
		};
		let scaffold = (meta, rsx! {
			<ScaffoldDocument
				name=spec.name.to_string()
				title=title
				tagline={taglined.contains(&spec.name)}
				sections=sections
			/>
		});
		let path = FwdPath::new(format!("{}.md", spec.name))?;
		docs.insert(
			&path,
			markdown_of(&cx.caller, scaffold, Some(MediaType::Toml)).await?,
		)
		.await?;
		written.push_str(&format!("{}/{path}\n", workspace.manifest.docs));
	}
	Response::ok_text(written).xok()
}

/// One section of a [`ScaffoldDocument`]: its heading and the empty data
/// blocks it owns.
#[derive(Debug, Default, Clone, PartialEq, Reflect)]
pub struct ScaffoldSection {
	/// The heading as the outline writes it.
	pub heading: SmolStr,
	/// The blocks the outline puts here.
	pub blocks: Vec<ScaffoldBlock>,
}

/// An empty data block of a scaffold: its name and its header row.
#[derive(Debug, Default, Clone, PartialEq, Reflect)]
pub struct ScaffoldBlock {
	/// The block's name, ie `price-list`.
	pub name: SmolStr,
	/// Its columns' names, comma separated.
	pub header: String,
}

/// A document as `eval/new` lays it out: its title, a todo for its tagline
/// where a check asks for one, a todo for its summary, and every section with
/// a todo and the empty data blocks it owns, so `check/todos` fails until the
/// clerk has been through.
#[template]
pub fn ScaffoldDocument(
	name: String,
	title: String,
	tagline: bool,
	sections: Vec<ScaffoldSection>,
) -> impl Bundle {
	let tagline = tagline.then(|| rsx! { <p><em>"TODO: the tagline"</em></p> });
	let sections = sections
		.iter()
		.map(|section| {
			let blocks = section
				.blocks
				.iter()
				.map(|block| {
					rsx! {
						<pre>
							<code {Attribute::bundle("data-info", format!("csv {}", block.name))}>
								{block.header.clone()}
							</code>
						</pre>
					}
				})
				.collect::<Vec<_>>();
			rsx! {
				<h2>{section.heading.to_string()}</h2>
				<p>{format!("TODO: {}.", section.heading)}</p>
				{blocks}
			}
		})
		.collect::<Vec<_>>();
	rsx! {
		<h1>{title}</h1>
		{tagline}
		<p>{format!("TODO: the summary paragraph of {name}, its conclusions in a few sentences.")}</p>
		{sections}
	}
}

#[cfg(test)]
mod test {
	use crate::prelude::*;
	use beet::prelude::*;

	#[beet::test]
	async fn scaffolds_from_the_outline() {
		let mut fixture = Fixture::new().await;
		fixture
			.refused("eval/new Acme Ada")
			.await
			.xpect_contains("not empty");
		for path in fixture
			.store
			.with_subfolder(fwd_path!("docs"))
			.list()
			.await
			.unwrap()
		{
			fixture
				.store
				.remove(&fwd_path!("docs").join(&path))
				.await
				.unwrap();
		}
		fixture
			.ok("eval/new Acme\\ Stalls Grace\\ Hopper")
			.await
			.xpect_eq(
				"actors/grace-hopper.md\ndocs/index.md\ndocs/product.md\ndocs/brand.md\n",
			);
		let today = Date::today();
		fixture.read("docs/index.md").await.xpect_eq(format!(
			"+++\ncreated = \"{today}\"\nupdated = \"{today}\"\nauthors = [\"actors/grace-hopper.md\"]\n+++\n\n# Acme Stalls\n\n\
			 *TODO: the tagline*\n\n\
			 TODO: the summary paragraph of index, its conclusions in a few sentences.\n\n\
			 ## Mission\n\nTODO: Mission.\n\n## Documents\n\nTODO: Documents.\n"
		));
		fixture.read("actors/grace-hopper.md").await.xpect_eq(
			"+++\ntitle = \"Grace Hopper\"\n\n[Actor]\nkind = \"Person\"\n+++\n",
		);
		fixture
			.read("docs/product.md")
			.await
			.xpect_contains("## Pricing\n\nTODO: Pricing.\n\n```csv price-list\nline,price_ex_gst\n```\n");
		// the scaffold has every shape but the brand document's name, which
		// is still a todo under a decided title
		fixture
			.ok("eval/results")
			.await
			.xpect_contains("13 of 15 checks pass.")
			.xpect_contains("| `structure.index-name-agreed` | fail |");
	}
}
