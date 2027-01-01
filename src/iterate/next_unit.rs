use crate::prelude::*;
use beet::prelude::*;

/// One turn of the loop: computes the [`NextStep`] of the workspace above it,
/// appends the decision to the loop's thread and requests the unit of work it
/// names of the url space it is a route of, `<verb>/<first target>`, ie
/// `grade/product` or `build/acme_course/01-business-plan`, the role's route
/// building a thread for that unit. Fails where the loop stops: on `done`,
/// its break, on `coach`, a sitting only a person can hold, saying which
/// claim to sit down with, and on the step it just took, unchanged: the unit
/// changed nothing `eval/next` reads, so taking it again would only repeat it.
///
/// ```bsx
/// <Route path="iterate" {ThreadRoute{source:Document("templates/LoopThread.bsx")}}/>
/// <Route path="grade/:document" {ThreadRoute{source:Document("templates/GraderThread.bsx"), message:"grade {document}"}}/>
/// <!-- templates/LoopThread.bsx -->
/// <Thread {(Sequence, MountThreadStore{path:"threads/loop"})}>
///     <Actor kind="Agent" {(DocMeta{title:"Loop"}, Fallback)}>
///         <RepeatTimes total_times=3><NextUnit/></RepeatTimes>
///         <EndWith/>
///     </Actor>
/// </Thread>
/// ```
///
/// Run by an actor of a thread, each decision is a post by that actor,
/// `<verb> <target>: <why>`, and the unit is requested with `spawned_by`
/// naming it, so every unit thread, and every join of one, names the
/// decision that asked for it. Outside a thread it requests the unit alone.
///
/// A verb with no route errors with the router's own not-found, so a loop
/// missing a role stops rather than skipping it, and so does a role whose
/// thread fails.
#[action]
#[derive(Debug, Default, Clone, Component, Reflect)]
#[reflect(Component, Default)]
pub async fn NextUnit(cx: ActionContext) -> Result<Outcome> {
	let step = NextStep::of(&cx.caller).await?;
	NextUnit::take(&cx.caller, &step).await
}

impl NextUnit {
	/// The request running `step`, `<verb>/<first target>`, none where the
	/// loop stops ([`Self::stop`]).
	pub fn path(step: &NextStep) -> Option<String> {
		match (&step.verb, step.targets.first()) {
			(NextVerb::Done | NextVerb::Coach, _) => None,
			(verb, Some(target)) => Some(format!("{}/{target}", verb.word())),
			(verb, None) => Some(verb.word().to_string()),
		}
	}

	/// The decision `step` is, as the loop's thread records it:
	/// `<verb> <target>: <why>`.
	pub fn decision(step: &NextStep) -> String {
		let unit = std::iter::once(step.verb.word().to_string())
			.chain(step.targets.first().map(ToString::to_string))
			.collect::<Vec<_>>()
			.join(" ");
		match step.why.is_empty() {
			true => unit,
			false => format!("{unit}: {}", step.why),
		}
	}

	/// Why the loop stops at `step`, none where it runs a unit: `done`, or a
	/// coach's sitting, a person's to hold, naming the claim.
	pub fn stop(step: &NextStep) -> Option<String> {
		match (&step.verb, step.targets.first()) {
			(NextVerb::Done, _) => Some("done".into()),
			(NextVerb::Coach, Some(claim)) => Some(format!(
				"sit down with the coach on {claim}, its sitting entered by its url, `coach/{claim}`"
			)),
			(NextVerb::Coach, None) => Some("sit down with the coach".into()),
			_ => None,
		}
	}

	/// Take `step` from `caller`: record the decision, then request its unit
	/// of the url space `caller` is a route of, spawned by the decision,
	/// passing once it answers, failing where the loop stops.
	async fn take(caller: &AsyncEntity, step: &NextStep) -> Result<Outcome> {
		if Self::repeats(caller, step).await? {
			info!("next: {}", Self::unchanged(step));
			return Outcome::FAIL.xok();
		}
		let decision = Self::decide(caller, step).await?;
		if let Some(stop) = Self::stop(step) {
			info!("next: {stop}");
			return Outcome::FAIL.xok();
		}
		let Some(path) = Self::path(step) else {
			bevybail!("`{}` names no unit", Self::decision(step));
		};
		info!("next: {path}");
		let request = match &decision {
			Some(post) => {
				Request::get(&path).with_param("spawned-by", post.as_str())
			}
			None => Request::get(&path),
		};
		let response = RouteCall::from(request).exchange(caller).await?;
		let status = response.status();
		let text = response.text().await?;
		if !status.is_ok() {
			bevybail!("the unit `{path}` answered {status}: {text}");
		}
		debug!("{path}: {text}");
		Outcome::PASS.xok()
	}

	/// Why the loop stops on `step` taken again unchanged: a document's
	/// todos left open are the owner's, so a write names the document's
	/// interview.
	pub fn unchanged(step: &NextStep) -> String {
		let decision = Self::decision(step);
		match (&step.verb, step.targets.first()) {
			(NextVerb::Write, Some(document)) => format!(
				"`{decision}` again, and the last unit changed nothing it reads: \
				 its open todos wait on the owner, in the sitting `interview/{document}`"
			),
			_ => format!(
				"`{decision}` again, and the last unit changed nothing it reads: \
				 stopping rather than repeating it"
			),
		}
	}

	/// Whether `step` is the one `caller` took last, unchanged, keeping it as
	/// the last otherwise. A loop's turn is built per run, so this compares
	/// within one run only.
	async fn repeats(caller: &AsyncEntity, step: &NextStep) -> Result<bool> {
		let step = step.clone();
		caller
			.with(move |mut entity| {
				let repeats =
					entity.get::<LastStep>().is_some_and(|last| last.0 == step);
				entity.insert(LastStep(step));
				repeats
			})
			.await
	}

	/// Append `step`'s decision to the thread `caller` runs in, by the actor
	/// running this turn, answering the path of the post's document: none
	/// outside a thread.
	async fn decide(
		caller: &AsyncEntity,
		step: &NextStep,
	) -> Result<Option<DocPath>> {
		let decision = Self::decision(step);
		caller
			.with_state::<(
				ThreadRecordsQuery,
				Query<&Thread>,
				Query<&ChildOf>,
				Query<&ActorRef>,
			), _>(
				move |entity,
				      (mut thread_records, threads, parents, actors)|
				      -> Result<Option<DocPath>> {
					let Some(actor) = parents
						.iter_ancestors_inclusive(entity)
						.find_map(|ancestor| actors.get(ancestor).ok())
					else {
						return Ok(None);
					};
					let thread = thread_records.thread_id(entity)?;
					let post = AgentPost::new_text(
						(**actor).clone(),
						thread,
						decision,
						PostStatus::Completed,
					);
					let id = post.id();
					thread_records.push_post(entity, post)?;
					threads
						.get(thread_records.thread_entity(entity)?)?
						.post_path(id)
						.map(Some)
				},
			)
			.await?
	}
}

/// The step a [`NextUnit`] took last, so a turn finding it unchanged stops.
#[derive(Component)]
struct LastStep(NextStep);

#[cfg(test)]
mod test {
	use crate::prelude::*;
	use beet::prelude::*;

	/// A step naming `verb` on `targets`.
	fn step(verb: NextVerb, targets: &[&str]) -> NextStep {
		NextStep {
			verb,
			targets: targets
				.iter()
				.map(|target| SmolStr::new(*target))
				.collect(),
			why: default(),
			documents: default(),
			rubrics: default(),
		}
	}

	/// A `Repeat` over a turn taking `next` in a url space with no routes,
	/// answering the loop's outcome.
	async fn repeat(next: NextStep) -> Result<Outcome> {
		let mut world = (AsyncPlugin, RouterPlugin).into_world();
		let router = world.spawn(Router).id();
		let repeat = world.spawn((ChildOf(router), Repeat::new())).id();
		world.spawn((
			ChildOf(repeat),
			Action::<(), Outcome>::new_async(
				async move |cx: ActionContext| -> Result<Outcome> {
					NextUnit::take(&cx.caller, &next).await
				},
			),
		));
		world.entity_mut(repeat).call::<(), Outcome>(()).await
	}

	#[beet::test]
	fn a_unit_is_its_verb_and_first_target() {
		NextUnit::path(&step(NextVerb::Grade, &["product", "market"]))
			.xpect_eq(Some("grade/product".to_string()));
		NextUnit::path(&step(NextVerb::Build, &[
			"acme_course/01-business-plan",
		]))
		.xpect_eq(Some("build/acme_course/01-business-plan".to_string()));
		NextUnit::path(&step(NextVerb::Done, &[])).xpect_none();
		NextUnit::path(&step(NextVerb::Coach, &["per-weekend"])).xpect_none();
	}

	/// `done` breaks the loop, requesting nothing: a `Repeat` never passes,
	/// so its only way out is a turn that fails.
	#[beet::test]
	async fn done_breaks_the_loop() {
		repeat(step(NextVerb::Done, &[]))
			.await
			.unwrap()
			.xpect_eq(Outcome::FAIL);
	}

	/// A step unchanged by the unit it ran stops the loop rather than taking
	/// it again: the first turn requests the unit, the second stops.
	#[beet::test]
	async fn an_unchanged_step_stops_the_loop() {
		let mut world = (AsyncPlugin, RouterPlugin).into_world();
		let router = world.spawn(Router).id();
		let taken = std::sync::Arc::new(core::sync::atomic::AtomicU32::new(0));
		let counter = taken.clone();
		world.spawn((ChildOf(router), PathPartial::new("write"), children![(
			PathPartial::new("market"),
			Action::<Request, Response>::new_pure(
				move |_: ActionContext<Request>| {
					counter.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
					Response::ok().xok()
				}
			),
		)]));
		let repeat = world.spawn((ChildOf(router), Repeat::new())).id();
		let next = step(NextVerb::Write, &["market"]);
		world.spawn((
			ChildOf(repeat),
			Action::<(), Outcome>::new_async(
				async move |cx: ActionContext| -> Result<Outcome> {
					NextUnit::take(&cx.caller, &next).await
				},
			),
		));
		world
			.entity_mut(repeat)
			.call::<(), Outcome>(())
			.await
			.unwrap()
			.xpect_eq(Outcome::FAIL);
		taken.load(core::sync::atomic::Ordering::SeqCst).xpect_eq(1);
	}

	/// A verb with no route stops the loop with the router's not-found,
	/// rather than skipping the unit.
	#[beet::test]
	async fn a_verb_with_no_route_fails_loudly() {
		repeat(step(NextVerb::Scaffold, &["docs/"]))
			.await
			.unwrap_err()
			.to_string()
			.xpect_contains("the unit `scaffold/docs/` answered 404 Not Found");
	}
}
