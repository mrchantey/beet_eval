// named, since the input claim of beet's prelude is another `Claim`
use crate::prelude::Claim;
use crate::prelude::*;
use beet::prelude::*;

/// Where the subject needs work next: one unit of work, why, and the tables the
/// choice was made from. `eval/next` computes it from the same run as
/// [`Results`] and the claims register, in this order:
///
/// 1. [`Scaffold`](NextVerb::Scaffold) when no document of the outline exists.
/// 2. [`Write`](NextVerb::Write) the first missing document, then the document
///    failing the most shape checks: shape before substance.
/// 3. [`Write`](NextVerb::Write) the first document holding a decision
///    in a section no claim's blocks name, so the clerk adds the section to
///    the claim it rests on, or raises one when none does: a decision is the
///    coach's to challenge, and the coach only ever holds claims. The lead's
///    todos are its summary, resting on its sections' claims.
/// 4. [`Write`](NextVerb::Write) the first document holding an unsorted todo,
///    so the clerk sorts each into a decision or a claim: a scaffold's
///    todos name no kind, and a decision left unsorted never reaches the
///    coach.
///    A document sorted is claimed before the next is sorted.
/// 5. [`Coach`](NextVerb::Coach) the claim [`Claim::pick`] picks, the root
///    of the plan first, when the register holds a fatal claim at evidence 0
///    or 1.
/// 6. [`Grade`](NextVerb::Grade) every document written with no todos open but
///    ungraded, or graded before its last `updated`.
/// 7. [`Build`](NextVerb::Build) the first reader rubric fully met, with a
///    [`RenderSpec`] and nothing built for it, whose answers are unwritten or
///    approved ([`FormStage`]): the builder writes the answers of the one and
///    builds the other. A form whose answers await review waits for a person.
/// 8. [`Write`](NextVerb::Write) the document with the most open todos and the
///    widest gap to the owner rubric, weighing a todo as two levels.
/// 9. [`Done`](NextVerb::Done) when nothing is left.
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct NextStep {
	/// The unit of work.
	pub verb: NextVerb,
	/// What it is done to: a document, the documents to grade, a
	/// `<suite>/<rubric>` to build, a claim to coach, `docs/` to scaffold;
	/// empty when done.
	pub targets: Vec<SmolStr>,
	/// Why this unit and not another, one paragraph.
	pub why: String,
	/// Every document of the outline, in its order.
	pub documents: Vec<DocumentRow>,
	/// Every rubric of every suite.
	pub rubrics: Vec<RubricRow>,
}

impl NextStep {
	/// The triage over one run: the documents of the outline in order, each
	/// weighed by its todos, its shape failures, its gaps to the owner and the
	/// reader rubrics and its grading, then the unit of work by the order
	/// above. `forms` names how far each rubric's form has come.
	pub fn compute(
		workspace: &LoadedWorkspace,
		documents: &mut DocumentSet,
		verdicts: &[(EvalId, CheckVerdict)],
		results: &Results,
		forms: &[(RubricRef, FormStage)],
	) -> Result<Self> {
		let document_suite = workspace.document_suite()?.manifest.name.clone();
		let outline = workspace.outline()?;
		let docs = &workspace.manifest.docs;
		let judged = workspace
			.evals
			.iter()
			.filter(|suite_eval| !suite_eval.eval.is_checked())
			.map(|suite_eval| &suite_eval.eval)
			.collect::<Vec<_>>();
		let anchored_in = |eval: &Eval, name: &str| {
			eval.anchor_or_namespace().document_name() == name
		};
		let todos = documents.todos();
		let claims = workspace.claims();
		// each document's presence and last substantive edit
		let read = outline
			.documents
			.iter()
			.map(|spec| {
				let document = documents.get(&spec.name).cloned();
				let updated = document.as_ref().and_then(|document| {
					documents.query(|query| {
						query.meta(document.root).and_then(|meta| meta.updated)
					})
				});
				(document.is_some(), updated)
			})
			.collect::<Vec<_>>();
		let documents_rows = outline
			.documents
			.iter()
			.zip(read)
			.map(|(spec, (present, updated))| {
				let name = spec.name.as_str();
				let mut owner_gap = 0;
				let mut reader_gap = 0;
				for rubric in &results.rubrics {
					for citation in &rubric.citations {
						let Some(eval) =
							judged.iter().find(|eval| eval.id == citation.eval)
						else {
							continue;
						};
						if !anchored_in(eval, name) {
							continue;
						}
						let gap = match citation.status {
							CitationStatus::Met => 0,
							CitationStatus::Awaiting => {
								citation.level.get() as u32
							}
							CitationStatus::Failing { got } => {
								citation.level.get().saturating_sub(got.get())
									as u32
							}
						};
						match rubric.id.suite() == document_suite {
							true => owner_gap += gap,
							false => reader_gap += gap,
						}
					}
				}
				let judged_here = judged
					.iter()
					.filter(|eval| anchored_in(eval, name))
					.collect::<Vec<_>>();
				let graded = judged_here
					.iter()
					.filter(|eval| {
						results.grades.as_ref().is_some_and(|grades| {
							grades.get(&eval.id).is_some()
						})
					})
					.count() as u32;
				let stale = graded > 0
					&& match (&results.grades, updated) {
						(Some(grades), Some(updated)) => {
							updated > PrecisionDate::from(grades.date)
						}
						_ => false,
					};
				let open = todos
					.iter()
					.filter(|(document, _)| {
						DocumentSet::top_level(document) == name
					})
					.map(|(_, todo)| todo)
					.collect::<Vec<_>>();
				let decisions = open
					.iter()
					.filter(|todo| todo.kind == TodoKind::Decision)
					.collect::<Vec<_>>();
				DocumentRow {
					document: spec.name.clone(),
					present,
					todos: open.len() as u32,
					unsorted: open
						.iter()
						.filter(|todo| todo.kind == TodoKind::Unsorted)
						.count() as u32,
					decisions: decisions.len() as u32,
					// the lead's todos are its summary, drawn from the
					// sections and resting on their claims
					unclaimed: decisions
						.iter()
						.filter(|todo| {
							todo.section.as_deref().is_some_and(|section| {
								!claims.iter().any(|claim| {
									claim.rests_in(name, Some(section))
								})
							})
						})
						.count() as u32,
					shape_failures: verdicts
						.iter()
						.filter(|(_, verdict)| {
							!verdict.pass
								&& verdict
									.documents
									.iter()
									.any(|document| document == name)
						})
						.map(|(id, _)| id.clone())
						.collect(),
					owner_gap,
					reader_gap,
					graded,
					judged: judged_here.len() as u32,
					updated,
					stale,
				}
			})
			.collect::<Vec<_>>();
		let rubric_rows =
			results.rubrics.iter().map(RubricResult::row).collect();
		let (verb, targets, why) = Self::choose(
			workspace,
			docs,
			&documents_rows,
			&claims,
			results,
			forms,
			&document_suite,
		);
		Self {
			verb,
			targets,
			why,
			documents: documents_rows,
			rubrics: rubric_rows,
		}
		.xok()
	}

	/// The unit of work, its targets and why, in the order the type
	/// documents.
	fn choose(
		workspace: &LoadedWorkspace,
		docs: &FwdPath,
		rows: &[DocumentRow],
		claims: &[&Claim],
		results: &Results,
		forms: &[(RubricRef, FormStage)],
		document_suite: &str,
	) -> (NextVerb, Vec<SmolStr>, String) {
		let absent = rows.iter().filter(|row| !row.present).collect::<Vec<_>>();
		if absent.len() == rows.len() {
			return (
				NextVerb::Scaffold,
				vec![format!("{docs}/").into()],
				format!(
					"{docs}/ is empty: `eval/new <name> <author>`, then a sitting on \
					 the index."
				),
			);
		}
		if let Some(first) = absent.first() {
			return (
				NextVerb::Write,
				vec![first.document.clone()],
				format!(
					"{docs}/{} does not exist, and `eval/new` refuses a non-empty \
					 {docs}/, so it is scaffolded by hand from the outline's sections.",
					first.document
				),
			);
		}
		let mut shaped = rows
			.iter()
			.filter(|row| !row.shape_failures.is_empty())
			.collect::<Vec<_>>();
		shaped.sort_by_key(|row| std::cmp::Reverse(row.shape_failures.len()));
		if let Some(row) = shaped.first() {
			return (
				NextVerb::Write,
				vec![row.document.clone()],
				format!(
					"{docs}/{} fails {} shape check(s): {}. Shape before substance.",
					row.document,
					row.shape_failures.len(),
					row.shape_failures
						.iter()
						.map(EvalId::to_string)
						.collect::<Vec<_>>()
						.join(", ")
				),
			);
		}
		if let Some(row) = rows.iter().find(|row| row.unclaimed > 0) {
			return (
				NextVerb::Write,
				vec![row.document.clone()],
				format!(
					"{docs}/{} holds {} decision(s) in sections no claim names: \
					 add each section to the claim it rests on with `eval/put`, or \
					 raise a claim when none does.",
					row.document, row.unclaimed
				),
			);
		}
		if let Some(row) = rows.iter().find(|row| row.unsorted > 0) {
			return (
				NextVerb::Write,
				vec![row.document.clone()],
				format!(
					"{docs}/{} holds {} unsorted todo(s): sort each into a decision only the \
					 owner can make or a claim, true or false whatever they choose, \
					 and add each decision to the register's claim it rests on for \
					 the coach.",
					row.document, row.unsorted
				),
			);
		}
		if let Some(claim) =
			Claim::pick(claims.iter().copied(), workspace.outline().ok())
				.filter(|claim| claim.needs_coaching())
		{
			return (
				NextVerb::Coach,
				vec![claim.id.clone()],
				format!(
					"{} is fatal at evidence {} ({}): {}",
					claim.id,
					claim.evidence,
					claim.evidence.word(),
					claim.claim
				),
			);
		}
		let to_grade =
			rows.iter()
				.filter(|row| {
					row.todos == 0
						&& row.judged > 0 && (row.graded < row.judged || row.stale)
				})
				.collect::<Vec<_>>();
		if !to_grade.is_empty() {
			let why = to_grade
				.iter()
				.map(|row| match row.stale {
					true => format!(
						"{} is graded before its last edit on {}",
						row.document,
						row.updated
							.map(|date| date.to_string())
							.unwrap_or_default()
					),
					false if row.graded > 0 => format!(
						"{} is written with no todos open and {} of {} evals ungraded",
						row.document,
						row.judged - row.graded,
						row.judged
					),
					false => format!(
						"{} is written with no todos open and ungraded",
						row.document
					),
				})
				.collect::<Vec<_>>()
				.join("; ");
			return (
				NextVerb::Grade,
				to_grade.iter().map(|row| row.document.clone()).collect(),
				format!("{why}."),
			);
		}
		let stage = |id: &RubricRef| {
			forms
				.iter()
				.find(|(reference, _)| reference == id)
				.map(|(_, stage)| *stage)
				.unwrap_or(FormStage::Unanswered)
		};
		let met = results
			.rubrics
			.iter()
			.filter(|rubric| {
				let row = rubric.row();
				rubric.id.suite() != document_suite
					&& row.failing == 0
					&& row.awaiting == 0
					&& workspace
						.suite(rubric.id.suite())
						.and_then(|suite| suite.render_spec(rubric.id.rubric()))
						.is_some()
			})
			.collect::<Vec<_>>();
		let reviewing = met
			.iter()
			.filter(|rubric| stage(&rubric.id) == FormStage::Awaiting)
			.map(|rubric| format!("`eval/answers {}`", rubric.id))
			.collect::<Vec<_>>();
		let reviewing = match reviewing.is_empty() {
			true => String::new(),
			false => format!(
				" The answers of {} await a person's review.",
				reviewing.join(", ")
			),
		};
		let ready = met
			.iter()
			.filter(|rubric| {
				matches!(
					stage(&rubric.id),
					FormStage::Unanswered | FormStage::Approved
				)
			})
			.collect::<Vec<_>>();
		if let Some(first) = ready.first() {
			let more = match ready.len() {
				1 => String::new(),
				count => format!("; {} more form(s) are ready too", count - 1),
			};
			let task = match stage(&first.id) {
				FormStage::Approved => format!(
					"its answers are approved and nothing is in {}/ for it: build it",
					workspace.manifest.dist
				),
				_ => "no answers are written for it: write them for review"
					.to_string(),
			};
			return (
				NextVerb::Build,
				vec![first.id.as_str().into()],
				format!(
					"every citation of {} is met and {task}{more}.{reviewing}",
					first.id
				),
			);
		}
		let mut scored = rows
			.iter()
			.map(|row| (row, row.todos * 2 + row.owner_gap))
			.collect::<Vec<_>>();
		scored.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
		match scored.first() {
			Some((row, score)) if *score > 0 => {
				let reader = match row.reader_gap {
					0 => String::new(),
					gap => format!(", reader gap {gap}"),
				};
				(
					NextVerb::Write,
					vec![row.document.clone()],
					format!(
						"{} todo(s) open and an owner gap of {}{reader}, the most of any \
						 document.{reviewing}",
						row.todos, row.owner_gap
					),
				)
			}
			_ => (
				NextVerb::Done,
				Vec::new(),
				format!(
					"no todos open, every owner citation met, every ready form built.{reviewing}"
				),
			),
		}
	}
}

/// The step as the triage prints it: the unit of work and why, then the
/// document and rubric tables.
#[template]
pub fn NextReport(#[prop(required)] step: NextStep) -> impl Bundle {
	let target = match step.targets.is_empty() {
		true => String::new(),
		false => format!(" {}", step.targets.join(", ")),
	};
	let documents = step
		.documents
		.iter()
		.map(|row| {
			let present = match row.present {
				true => "yes",
				false => "no",
			};
			let stale = match row.stale {
				true => " stale",
				false => "",
			};
			rsx! {
				<tr>
					<td>{row.document.to_string()}</td>
					<td>{present}</td>
					<td>{row.todos.to_string()}</td>
					<td>{format!("{}/{}/{}", row.unsorted, row.decisions, row.unclaimed)}</td>
					<td>{row.shape_failures.len().to_string()}</td>
					<td>{row.owner_gap.to_string()}</td>
					<td>{row.reader_gap.to_string()}</td>
					<td>{format!("{}/{}{stale}", row.graded, row.judged)}</td>
					<td>{row.updated.map(|date| date.to_string()).unwrap_or_default()}</td>
				</tr>
			}
		})
		.collect::<Vec<_>>();
	let rubrics = step
		.rubrics
		.iter()
		.map(|row| {
			rsx! {
				<tr>
					<td>{row.rubric.to_string()}</td>
					<td>{row.met.to_string()}</td>
					<td>{row.failing.to_string()}</td>
					<td>{row.awaiting.to_string()}</td>
				</tr>
			}
		})
		.collect::<Vec<_>>();
	rsx! {
		<h2>{format!("Next: {}{target}", step.verb.word())}</h2>
		<p>{step.why.clone()}</p>
		<h2>"Documents"</h2>
		<table>
			<tr>
				<th>"Document"</th><th>"Present"</th><th>"Todos"</th><th>"Unsorted/decisions/unclaimed"</th><th>"Shape failures"</th>
				<th>"Owner gap"</th><th>"Reader gap"</th><th>"Graded"</th><th>"Updated"</th>
			</tr>
			{documents}
		</table>
		<h2>"Rubrics"</h2>
		<table>
			<tr><th>"Rubric"</th><th>"Met"</th><th>"Failing"</th><th>"Awaiting"</th></tr>
			{rubrics}
		</table>
	}
}

/// The kinds of unit of work, each a role's turn.
#[derive(
	Debug, Clone, Copy, PartialEq, Eq, Reflect, Serialize, Deserialize,
)]
pub enum NextVerb {
	/// `eval/new` lays out the documents from the outline, every body a todo.
	Scaffold,
	/// The clerk writes a document from the sources and the owner's answers.
	Write,
	/// The grader grades documents against the worksheet.
	Grade,
	/// The builder fills a reader's form.
	Build,
	/// The coach runs a sitting on a claim.
	Coach,
	/// Nothing is left.
	Done,
}

impl NextVerb {
	/// The verb as the triage prints it, ie `write`.
	pub fn word(&self) -> &'static str {
		match self {
			Self::Scaffold => "scaffold",
			Self::Write => "write",
			Self::Grade => "grade",
			Self::Build => "build",
			Self::Coach => "coach",
			Self::Done => "done",
		}
	}
}

/// One document as the triage weighs it.
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct DocumentRow {
	/// The document's name in the outline.
	pub document: SmolStr,
	/// Whether it exists, as a file or a directory with an index.
	pub present: bool,
	/// The todos open in it and its children.
	pub todos: u32,
	/// Of those, the ones naming no kind, for the clerk to sort.
	pub unsorted: u32,
	/// Of those, the decisions, which only the owner can answer.
	pub decisions: u32,
	/// Of those, the ones whose section no claim's block names.
	pub unclaimed: u32,
	/// The failing checks that concern its shape.
	pub shape_failures: Vec<EvalId>,
	/// The levels still missing to the owner rubric, over the evals anchored
	/// here.
	pub owner_gap: u32,
	/// The same over every reader rubric.
	pub reader_gap: u32,
	/// How many of the judged evals anchored here are graded.
	pub graded: u32,
	/// How many judged evals are anchored here.
	pub judged: u32,
	/// Its frontmatter's `updated`.
	pub updated: Option<PrecisionDate>,
	/// Whether it changed after its grades were given.
	pub stale: bool,
}

/// One rubric as the triage counts it.
#[derive(Debug, Clone, PartialEq, Reflect, Serialize, Deserialize)]
pub struct RubricRow {
	/// The rubric, `<suite>/<rubric>`.
	pub rubric: RubricRef,
	/// Citations met.
	pub met: u32,
	/// Citations failing.
	pub failing: u32,
	/// Citations awaiting a grader.
	pub awaiting: u32,
}
